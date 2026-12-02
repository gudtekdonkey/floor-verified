// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {Math} from "@openzeppelin/contracts/utils/math/Math.sol";
import {IFloorAmm} from "../../interfaces/IFloorAmm.sol";
import {FloorSqrtV2 as Q} from "./FloorSqrtV2.sol";







library FloorQuoteV2 {

    uint256 internal constant N0 = 1_000_000_000_000_000;
    uint8 internal constant TOKEN_DECIMALS_MIN = 6;
    uint8 internal constant TOKEN_DECIMALS_MAX = 24;
    uint8 internal constant QUOTE_DECIMALS_MAX = 30;
    uint256 internal constant RANGES_MAX = 48;

    uint256 internal constant REL_END = 340000000000000000000000000000000000000;

    uint8 internal constant ERR_QUOTE_ROW_CANNOT_OPEN = 17;

    uint8 internal constant KIND_BONDING = 0;
    uint8 internal constant KIND_TAIL = 5;

    uint256 private constant U64 = type(uint64).max;
    uint256 private constant U128 = type(uint128).max;


    struct Seg {
        uint8 kind;
        bool flat;
        uint128 relB;
        uint64 share;
    }

    struct QuoteRange {
        uint256 sqrtA;
        uint256 sqrtB;
        uint256 tokens;
        uint8 kind;
    }


    function sqrtP0(uint256 capCents, uint256 quoteUsdCentsX64, uint256 quoteDecimals) internal pure returns (bool, uint256) {
        if (quoteUsdCentsX64 == 0 || quoteDecimals > QUOTE_DECIMALS_MAX || capCents == 0) return (false, 0);
        if (capCents > U64 || quoteUsdCentsX64 > U128) return (false, 0);
        uint256 a = capCents * 10 ** quoteDecimals;
        uint256 den = quoteUsdCentsX64 * N0;

        if (a >= den << 48) return (false, 0);
        uint256 s = Math.sqrt(Math.mulDiv(a, 1 << (64 + 2 * Q.FRAC), den));
        if (s == 0 || s > Q.SQRT_TAIL_END) return (false, 0);
        return (true, s);
    }


    function rangesAt(uint256 launchCap, uint256 quoteUsdCentsX64, uint256 quoteDecimals, uint256 tokenDecimals, Seg[] memory segs)
        internal
        pure
        returns (bool, QuoteRange[] memory out)
    {
        if (tokenDecimals < TOKEN_DECIMALS_MIN || tokenDecimals > TOKEN_DECIMALS_MAX) return (false, out);
        if (launchCap > U128 / 100 || launchCap * 100 > U64) return (false, out);
        (bool ok, uint256 p0) = sqrtP0(launchCap * 100, quoteUsdCentsX64, quoteDecimals);
        if (!ok) return (false, out);
        uint256 n = segs.length;
        if (n > RANGES_MAX || n == 0) return (false, out);
        out = new QuoteRange[](n);
        uint256 lo = p0;
        uint256 left = N0;
        for (uint256 i; i < n; ++i) {
            Seg memory g = segs[i];
            bool last = i + 1 == n;
            if (last != (g.kind == KIND_TAIL)) return (false, out);
            uint256 hi;
            if (last) {
                hi = Q.SQRT_TAIL_END;
            } else if (g.flat) {
                hi = lo;
            } else {
                (ok, hi) = _abs(p0, g.relB);
                if (!ok) return (false, out);
            }
            if (hi < lo || (!g.flat && hi == lo)) return (false, out);
            uint256 tokens = last ? left : Math.min(g.share, left);
            left -= tokens;
            if (g.flat) {
                uint256 m;
                (ok, m) = Q.flatMoneyForTokens(lo, tokens, false);
                if (!ok || (g.kind == KIND_BONDING && m == 0)) return (false, out);
            } else if (tokens > 0) {
                uint256 l;
                (ok, l) = Q.liquidityForTokens(lo, hi, tokens);
                if (!ok) return (false, out);
                if (!last) {
                    (ok,) = Q.moneyBetween(l, lo, hi, true);
                    if (!ok) return (false, out);
                }
            }
            out[i] = QuoteRange(lo, hi, tokens, g.kind);
            lo = hi;
        }
        return (true, out);
    }


    function quoteOpens(uint256 launchCap, uint256 quoteUsdCentsX64, uint256 quoteDecimals, uint256 tokenDecimals, Seg[] memory segs)
        internal
        pure
        returns (bool ok)
    {
        (ok,) = rangesAt(launchCap, quoteUsdCentsX64, quoteDecimals, tokenDecimals, segs);
    }


    function requireOpens(uint256 launchCap, uint256 quoteUsdCentsX64, uint256 quoteDecimals, uint256 tokenDecimals, Seg[] memory segs)
        internal
        pure
    {
        if (!quoteOpens(launchCap, quoteUsdCentsX64, quoteDecimals, tokenDecimals, segs)) {
            revert IFloorAmm.MathFailed(ERR_QUOTE_ROW_CANNOT_OPEN);
        }
    }


    function _abs(uint256 p0, uint256 rel) private pure returns (bool, uint256) {
        if (rel == 0 || rel >= REL_END) return (false, 0);
        uint256 s = (p0 * rel) >> 64;
        if (s > U128 || s == 0 || s >= Q.SQRT_TAIL_END) return (false, 0);
        return (true, s);
    }
}
