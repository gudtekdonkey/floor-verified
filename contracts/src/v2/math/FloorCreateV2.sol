// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IFloorAmm} from "../../interfaces/IFloorAmm.sol";
import {PresetCodecV2 as C} from "../codec/PresetCodecV2.sol";
import {FloorSqrtV2 as Q} from "./FloorSqrtV2.sol";
import {FloorQuoteV2} from "./FloorQuoteV2.sol";
import {FloorBookWalk as W} from "../engines/book/FloorBookWalk.sol";
import {FloorSplitRelay as SR} from "../engines/book/FloorSplitRelay.sol";







library FloorCreateV2 {

    uint256 internal constant N0 = 1_000_000_000_000_000;

    uint256 internal constant TOKENS_PER_PPB = 1_000_000;


    uint8 internal constant ERR_ZERO = 1;
    uint8 internal constant ERR_OVERFLOW = 2;
    uint8 internal constant ERR_BOOK_EMPTY = 5;
    uint8 internal constant ERR_SQRT_RANGE = 7;
    uint8 internal constant ERR_ROW_TOO_MANY_RANGES = 8;
    uint8 internal constant ERR_TEAM_BUY_OVER_SHARE = 12;
    uint8 internal constant ERR_QUOTE_ROW_CANNOT_OPEN = 17;
    uint8 internal constant ERR_ROW_TAIL = 22;

    uint256 private constant U128 = type(uint128).max;


    struct Ctx {
        uint256 quoteDecimals;
        uint256 quoteUsdCentsX64;
        uint256 tokenDecimals;
    }

    function _err(uint8 code) private pure {
        revert IFloorAmm.MathFailed(code);
    }


    function usdCentsToUnits(uint256 cents, Ctx memory ctx) internal pure returns (uint256 v) {
        if (ctx.quoteUsdCentsX64 == 0) _err(ERR_ZERO);
        if (ctx.quoteDecimals > 30) _err(ERR_OVERFLOW);

        v = ((cents * 10 ** ctx.quoteDecimals) << 64) / ctx.quoteUsdCentsX64;
        if (v > U128) _err(ERR_OVERFLOW);
    }


    function sqrtP0For(uint256 launchCapUsdCents, Ctx memory ctx) internal pure returns (uint256 s) {
        bool ok;
        (ok, s) = FloorQuoteV2.sqrtP0(launchCapUsdCents, ctx.quoteUsdCentsX64, ctx.quoteDecimals);
        if (!ok) _err(ERR_QUOTE_ROW_CANNOT_OPEN);
    }


    function teamBuyBounds(C.Row memory row, Ctx memory ctx) internal pure returns (uint256, uint256) {
        uint256 cents = uint256(row.raiseUsdCents) * row.teamBuyShareBps / 10_000;
        return (0, usdCentsToUnits(cents, ctx));
    }



    function _edges(uint256 p0, C.RangeRow memory g) private pure returns (uint256 a, uint256 b) {
        a = _at(p0, g.sqrtARel);
        if (g.kind == C.KIND_TAIL) {
            b = Q.SQRT_TAIL_END;
        } else if (g.sqrtBRel == g.sqrtARel) {
            b = a;
        } else {
            b = _at(p0, g.sqrtBRel);
        }
        if (g.sqrtBRel != g.sqrtARel && b <= a) _err(ERR_QUOTE_ROW_CANNOT_OPEN);
    }

    function _at(uint256 p0, uint256 rel) private pure returns (uint256 s) {
        s = (p0 * rel) >> 64;
        if (s == 0 || s >= Q.SQRT_TAIL_END) _err(ERR_QUOTE_ROW_CANNOT_OPEN);
    }


    function _knot(uint256 p0, uint256 rel) private pure returns (uint256 s) {
        s = (p0 * rel) >> 32;
        if (s > U128) s = 0;
    }


    function empty(uint256 sqrtP, uint32[5] memory feePpm, uint256 n) internal pure returns (W.Book memory b) {
        b.sqrtP = sqrtP;
        b.feePpm = feePpm;
        b.kpot = true;
        b.ranges = new W.Range[](n);
    }


    function _push(W.Book memory b, uint256 a, uint256 c, uint256 tokens, uint256 kind) private pure {
        uint256 n = b.nRanges;
        if (n == W.RANGES_MAX) _err(ERR_ROW_TOO_MANY_RANGES);
        if (a == 0 || a > c || c > Q.SQRT_TAIL_END || (n > 0 && b.ranges[n - 1].sqrtB != a)) _err(ERR_SQRT_RANGE);
        W.Range memory r = b.ranges[n];
        (r.sqrtA, r.sqrtB, r.tokens, r.askLeft, r.kind) = (a, c, tokens, tokens, kind);
        b.nRanges = n + 1;
    }


    function _check(W.Book memory b) private pure {
        uint256 n = b.nRanges;
        if (n == 0 || n > W.RANGES_MAX || b.nBands > W.BANDS_MAX) _err(ERR_BOOK_EMPTY);
        if (b.sqrtP == 0 || b.sqrtP > Q.SQRT_TAIL_END) _err(ERR_SQRT_RANGE);
        for (uint256 i; i < n; ++i) {
            W.Range memory r = b.ranges[i];
            if (r.sqrtA == 0 || r.sqrtA > r.sqrtB || (i > 0 && b.ranges[i - 1].sqrtB != r.sqrtA)) _err(ERR_SQRT_RANGE);
            if (r.askLeft + r.back > type(uint64).max) _err(ERR_OVERFLOW);
            if (r.kind == C.KIND_BONDING && i != 0) _err(ERR_SQRT_RANGE);
        }
        W.Range memory t = b.ranges[n - 1];
        if (t.sqrtB != Q.SQRT_TAIL_END || t.sqrtA == t.sqrtB) _err(ERR_SQRT_RANGE);
    }



    function createBook(C.Row memory row, uint256 sqrtP0) internal pure returns (W.Book memory b, uint256 raise) {
        uint256 n = row.nRanges;
        if (n > C.RANGES_MAX) _err(ERR_ROW_TOO_MANY_RANGES);
        b = empty(sqrtP0, row.feePpm, n);


        b.feeStartPpm = row.feeStartPpm;
        b.sqrtFeeA = _knot(sqrtP0, row.feeARel);
        b.sqrtFeeB = _knot(sqrtP0, row.feeBRel);
        uint256 left = N0;
        for (uint256 i; i < n; ++i) {
            C.RangeRow memory g = row.ranges[i];
            (uint256 a, uint256 c) = _edges(sqrtP0, g);
            uint256 t = uint256(g.sharePpb) * TOKENS_PER_PPB;
            if (t > left) t = left;
            if (g.kind == C.KIND_TAIL) t = left;
            if (a != c && t > 0) {

                (bool ok, uint256 l) = Q.liquidityForTokens(a, c, t);
                if (!ok) _err(ERR_QUOTE_ROW_CANNOT_OPEN);
                if (g.kind != C.KIND_TAIL) {
                    (ok,) = Q.moneyBetween(l, a, c, true);
                    if (!ok) _err(ERR_QUOTE_ROW_CANNOT_OPEN);
                }
            }
            _push(b, a, c, t, g.kind);
            left -= t;
        }
        if (n == 0 || b.ranges[n - 1].kind != C.KIND_TAIL) _err(ERR_ROW_TAIL);
        _check(b);
        W.Range memory r0 = b.ranges[0];
        bool ok0;
        uint256 m;
        if (r0.sqrtA == r0.sqrtB) {
            (ok0, m) = Q.flatMoneyForTokens(r0.sqrtA, r0.tokens, false);
            if (ok0 && m == 0) _err(ERR_QUOTE_ROW_CANNOT_OPEN);
        }
        (ok0, raise) = Q.flatMoneyForTokens(r0.sqrtA, r0.tokens, true);
        if (!ok0) _err(ERR_QUOTE_ROW_CANNOT_OPEN);
    }


    function quoteOpens(C.Row memory row, Ctx memory ctx) internal pure {
        if (ctx.tokenDecimals < FloorQuoteV2.TOKEN_DECIMALS_MIN || ctx.tokenDecimals > FloorQuoteV2.TOKEN_DECIMALS_MAX) {
            _err(ERR_QUOTE_ROW_CANNOT_OPEN);
        }
        createBook(row, sqrtP0For(row.launchCapUsdCents, ctx));
    }



    function teamBuyInto(W.Book memory b, uint256 gross, uint256 max) internal view returns (W.BookBuy memory r) {
        uint256 take = gross < max ? gross : max;
        if (take == 0) {
            r.gross = gross;
            r.refund = gross;
            r.sqrtBefore = b.sqrtP;
            r.sqrtAfter = b.sqrtP;
            return r;
        }

        W.SplitRow memory row;
        r = SR.buy(b, take, 0, row);
        r.refund += gross - take;
        r.gross = gross;
    }


    function requireUntraded(W.Book memory b, uint256 sqrtP0, bool sameTs) internal pure {
        if (!sameTs || b.sqrtP != sqrtP0 || b.ranges[0].askLeft != b.ranges[0].tokens) _err(ERR_TEAM_BUY_OVER_SHARE);
    }
}
