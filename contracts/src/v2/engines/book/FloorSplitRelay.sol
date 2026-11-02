// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IFloorAmm} from "../../../interfaces/IFloorAmm.sol";
import {FloorSqrtV2 as Q} from "../../math/FloorSqrtV2.sol";
import {FloorBookWalk as W} from "./FloorBookWalk.sol";
import {Math} from "@openzeppelin/contracts/utils/math/Math.sol";



library FloorSplitRelay {
    uint256 private constant U128 = type(uint128).max;




    function buy(W.Book memory b, uint256 gross, uint256 minTokens, W.SplitRow memory row)
        internal
        pure
        returns (W.BookBuy memory r)
    {
        W.WalkUp memory w;
        (r, w) = W.buyWalk(b, gross, minTokens);
        if (b.graduated) splitBuy(b, row, w, r);
    }


    function sell(W.Book memory b, uint256 tokens, uint256 minOut, W.SplitRow memory row)
        internal
        pure
        returns (W.BookSell memory r)
    {
        r = W.sellWalk(b, tokens, minOut);
        if (b.graduated) r.relay = _relay(b, row, 0, W.circ(b, row), 0);
    }


    function splitBuy(W.Book memory b, W.SplitRow memory row, W.WalkUp memory w, W.BookBuy memory r) internal pure {
        uint256 circ = W.circ(b, row);

        if (w.nPieces != 0) {
            r.split = _split(b, row, w, circ);
            b.floor = W._money(b.floor + r.split.dF);
            b.sqrtF = r.split.sqrtFNew;
        }
        r.relay = _relay(b, row, r.split.ckAdd, circ, r.split.ckTake);
    }



    function _ceilBps(uint256 x, uint256 bps) private pure returns (uint256) {
        return Math.mulDiv(x, bps, 10_000, Math.Rounding.Ceil);
    }


    function _flatUp1(uint256 sx, uint256 n) private pure returns (uint256) {
        (bool ok, uint256 v) = Q.flatMoneyForTokens(sx, n, true);
        return W._ov(ok, v);
    }



    function _fNeed(W.SplitRow memory row, uint256 sf, uint256 hi, uint256 n) private pure returns (uint256) {
        (bool ok, uint256 atF) = Q.flatMoneyForTokens(sf, n, true);
        if (!ok) atF = U128;
        (bool ok2, uint256 v) = Q.flatMoneyForTokens(hi, n, true);
        uint256 atPhi = ok2 ? _satBps(v, row.phiBps) : U128;
        return W._max(atF, atPhi);
    }



    function _ckTarget(W.SplitRow memory row, uint256 sp, uint256 sNew) private pure returns (uint256) {
        (bool ok, uint256 v) = Q.flatMoneyForTokens(sp, sNew, true);
        return ok ? _satBps(v, row.ckBps) : U128;
    }


    function _satBps(uint256 x, uint256 bps) private pure returns (uint256) {
        uint256 r = _ceilBps(x, bps);
        return r > U128 ? U128 : r;
    }



    function _split(W.Book memory b, W.SplitRow memory row, W.WalkUp memory w, uint256 sNew)
        internal
        pure
        returns (W.Split memory s)
    {
        uint256 held_ = W.ckHeld(b);
        uint256 fr = W.fOwn(b);
        uint256 fClaimsNow = W.fClaims(b);
        uint256 ck0 = W.ckMoney(b);
        uint256 sr = sNew;
        for (uint256 i; i < w.nPieces; ++i) sr -= w.pieces[i].tokens;
        uint256 f0 = fr;
        uint256 topNeed;
        for (uint256 i; i < w.nPieces; ++i) {
            W.Piece memory pc = w.pieces[i];
            sr += pc.tokens;
            uint256 dF;
            {

                uint256 cap = _ceilBps(pc.money, row.psi[pc.range]);
                uint256 c2 = Math.mulDiv(pc.money, b.sqrtF, pc.sqrtLo, Math.Rounding.Ceil);
                c2 = Math.mulDiv(c2, b.sqrtF, pc.sqrtLo, Math.Rounding.Ceil);
                if (c2 > cap) cap = c2;
                if (cap > pc.money) cap = pc.money;
                uint256 need = _fNeed(row, b.sqrtF, pc.sqrtHi, sr + held_);
                if (b.ranges[pc.range].kind != W.KIND_TAIL) topNeed = need;
                need = need > fr + fClaimsNow ? need - fr - fClaimsNow : 0;
                dF = W._min(cap, need);
            }
            fr += dF;
            uint256 rem = pc.money - dF;
            if (row.theta[pc.range] >= 10_000) {
                s.ckAdd += rem;
                continue;
            }

            uint256 ck;
            {
                uint256 target = _ckTarget(row, pc.sqrtHi, sr);
                uint256 have = ck0 + s.ckAdd;
                ck = W._min(rem, target > have ? target - have : 0);
            }
            uint256 mm = rem - ck;
            uint256 capPpm = row.msCap[pc.range];
            if (capPpm > 0) {
                uint256 capm = Math.mulDiv(pc.money, capPpm, 1_000_000);
                if (mm > capm) {
                    ck += mm - capm;
                    mm = capm;
                }
            }
            s.ckAdd += ck;
            s.ms += mm;
        }
        if (topNeed > fr + fClaimsNow) fr += _topUp(s, topNeed - fr - fClaimsNow, ck0);
        s.dF = fr - f0;
        (bool okr, uint256 sq) = Q.sqrtOfRatio(fr + fClaimsNow, sNew + held_);
        (bool okw, uint256 sw) = Q.sqrtScaleDownBps(b.sqrtP, row.wcBps);
        sq = okr ? sq : b.sqrtF;
        sw = okw ? sw : b.sqrtF;
        s.sqrtFNew = W._max(b.sqrtF, W._min(sq, sw));

        s.booked[2] = Math.mulDiv(s.ms, row.platformMsBps, 10_000);
        s.booked[3] = Math.mulDiv(s.ms, row.floorMsBps, 10_000);
        s.booked[row.msClass == 1 ? 0 : 1] = s.ms - s.booked[2] - s.booked[3];
    }



    function _topUp(W.Split memory s, uint256 short, uint256 ck0) private pure returns (uint256) {
        if (ck0 + s.ckAdd == 0) return 0;
        uint256 a = W._min(short, s.ckAdd);
        uint256 m2 = W._min(short - a, s.ms);
        s.ckTake = W._min(short - a - m2, ck0);
        s.ckAdd -= a;
        s.ms -= m2;
        return a + m2 + s.ckTake;
    }



    struct Seg {
        uint256 lo;
        uint256 hi;
        uint256 money;
        uint256 fIn;
    }


    function _slice(uint256 l, uint256 lo, uint256 hi, uint256 sf)
        private
        pure
        returns (uint256 money, uint256 tok, uint256 fIn, uint256 prem)
    {
        (bool ok1, uint256 m) = Q.moneyBetween(l, lo, hi, false);
        (bool ok2, uint256 t) = Q.tokensBetween(l, lo, hi, true);
        money = W._ov(ok1, m);
        tok = W._ov(ok2, t);
        fIn = W._min(money, _flatUp1(sf, tok));
        prem = money - fIn;
    }



    function _cutRoot(uint256 l, uint256 lo, uint256 hi, uint256 sf, uint256 left) private pure returns (uint256) {
        uint256 fHi = Math.mulDiv(sf, sf, hi, Math.Rounding.Ceil);
        uint256 lt = Math.mulDiv(left, Q.ONE, l);
        if (fHi > U128 || lt > U128 || hi + fHi > U128 || hi + fHi < lt) return lo;
        uint256 beta = hi + fHi - lt;
        uint256 root = beta > 2 * sf ? Math.sqrt((beta - 2 * sf) * (beta + 2 * sf)) : 0;
        uint256 x = beta + root;
        return x / 2 + (x & 1);
    }


    function _absorb(uint256 sf, uint256 edge, uint256 left) private pure returns (Seg memory g) {
        if (edge <= sf) return g;
        uint256 money = W._money(Math.mulDiv(left, edge, edge - sf));
        g = Seg(sf, edge, money, W._min(Math.mulDiv(money, sf, edge, Math.Rounding.Ceil), money));
    }




    function _mirror(
        W.Book memory b,
        uint256 top,
        uint256 left,
        uint256 tokCap,
        bool absorbLast,
        Seg[] memory out,
        uint256 n0,
        uint256 end
    ) private pure returns (uint256 n, uint256, uint256) {
        uint256 tokLeft = tokCap;
        uint256 sf = b.sqrtF;
        uint256 len = end - n0;
        if (left == 0 || tokLeft == 0 || len == 0 || top <= sf) return (0, 0, left);
        bool cutDone;
        for (uint256 i = b.nRanges; i > 0; --i) {
            W.Range memory r = b.ranges[i - 1];
            if (r.kind == W.KIND_BONDING || r.sqrtA == r.sqrtB || r.sqrtA >= top) continue;
            uint256 hi = W._min(top, r.sqrtB);
            uint256 lo = W._max(r.sqrtA, sf);
            if (hi <= lo) continue;
            (bool okL, uint256 l) = W.liquidity(r);
            l = W._ov(okL, l);
            if (l == 0) continue;
            if (absorbLast && n + 1 == len) break;
            (uint256 m, uint256 t, uint256 fi, uint256 pr) = _slice(l, lo, hi, sf);
            if (pr <= left && t <= tokLeft) {
                out[n0 + n++] = Seg(lo, hi, m, fi);
                left -= pr;
                tokLeft -= t;
                top = lo;
                if (left == 0 || tokLeft == 0 || n == len) break;
                continue;
            }
            (bool okT, uint256 at) = Q.sqrtAfterTokens(l, hi, tokLeft);
            if (!okT) at = lo;
            uint256 a = W._min(W._max(W._max(_cutRoot(l, lo, hi, sf, left), at), lo), hi);
            for (uint256 k; k <= W.CUT_NUDGES && a < hi; ++k) {
                (m, t, fi, pr) = _slice(l, a, hi, sf);
                if (pr <= left && t <= tokLeft) {
                    out[n0 + n++] = Seg(a, hi, m, fi);
                    left -= pr;
                    tokLeft -= t;
                    top = a;
                    break;
                }
                ++a;
            }
            cutDone = true;
            break;
        }
        if (absorbLast && !cutDone && left > 0 && tokLeft > 0 && n + 1 == len && top > sf) {
            Seg memory g = _absorb(sf, top, left);

            uint256 tok;
            if (g.money > 0) {
                (bool okl, uint256 lg) = Q.liquidityForMoney(g.lo, g.hi, g.money);
                (bool okt, uint256 tg) = Q.tokensBetween(W._ov(okl, lg), g.lo, g.hi, true);
                tok = W._ov(okt, tg);
            }
            if (g.money > 0 && tok <= tokLeft) {
                tokLeft -= tok;
                left -= g.money - g.fIn;
                out[n0 + n++] = g;
            }
        }
        return (n, tokCap - tokLeft, left);
    }



    function _dustToF(W.Book memory b, uint256 i, uint256 f) private pure {
        uint256 t = b.bandTokens[i];
        uint256 mine = t;
        if (f != 0) {
            (bool ok, uint256 c) = Q.flatTokensForMoney(f, b.bandFClaim[i], true);
            mine = W._min(W._ov(ok, c), t);
        }
        b.floorTokens += t;
        b.ckFloorTokens += t - mine;
    }






    function _relay(W.Book memory b, W.SplitRow memory row, uint256 extraCk, uint256 circ, uint256 ckOut)
        internal
        pure
        returns (W.Relay memory rl)
    {
        uint256 p = b.sqrtP;
        uint256 f = b.sqrtF;
        uint256 pool = b.ckAtF + extraCk;
        uint256 floor_ = b.floor - b.ckAtF;
        Seg[] memory segs = new Seg[](W.BANDS_MAX);
        uint256[] memory edge = new uint256[](W.BANDS_MAX + 1);
        uint256[] memory tok = new uint256[](W.BANDS_MAX);
        uint256[] memory claim = new uint256[](W.BANDS_MAX);
        bool[] memory cflag = new bool[](W.BANDS_MAX);
        uint256 n;

        for (uint256 i; i < b.nBands; ++i) {
            uint256 lo = b.bandEdge[i + 1];
            uint256 hi = b.bandEdge[i];
            uint256 fi = W._min(b.bandF[i], b.bandMoney[i]);
            pool += b.bandMoney[i] - fi;
            floor_ += fi;
            uint256 klo = W._max(lo, p);
            if (hi > klo && (b.bandTokens[i] != 0 || b.bandFClaim[i] != 0)) {
                if (n > 0 && edge[n] != hi) {
                    segs[n] = Seg(hi, edge[n], 0, 0);
                    edge[n + 1] = hi;
                    ++n;
                }
                edge[n] = hi;
                segs[n] = Seg(klo, hi, 0, 0);
                tok[n] = b.bandTokens[i];
                claim[n] = b.bandFClaim[i];
                cflag[n] = i < b.nC;
                edge[n + 1] = klo;
                ++n;
            } else if (b.bandTokens[i] != 0) {
                _dustToF(b, i, f);
            }
        }
        if (ckOut > pool) revert IFloorAmm.Overflow();
        pool -= ckOut;
        bool room = p > f && f > 0;
        if (room && n > 0 && edge[n] > p) {
            segs[n] = Seg(p, edge[n], 0, 0);
            edge[n + 1] = p;
            ++n;
        }
        uint256 nTop = n;
        uint256 lk = pool;
        if (room && n + 1 < W.BANDS_MAX) (n, lk) = _lay(b, rl, segs, edge, cflag, n, pool, floor_, row.cShareBps, circ);

        uint256 fIn;
        for (uint256 i = nTop; i < n; ++i) {
            fIn += segs[i].fIn;
        }
        b.floor = floor_ - fIn + lk;
        b.ckAtF = lk;
        rl.atF = lk;
        b.nBands = n;
        uint256 nc;
        for (uint256 i; i < W.BANDS_MAX; ++i) {
            bool live = i < n;
            b.bandEdge[i] = live || i == n ? edge[i] : 0;
            b.bandMoney[i] = live ? segs[i].money : 0;
            b.bandF[i] = live ? segs[i].fIn : 0;
            b.bandTokens[i] = live ? tok[i] : 0;
            b.bandFClaim[i] = live ? claim[i] : 0;
            if (live && cflag[i]) ++nc;
        }
        b.bandEdge[W.BANDS_MAX] = n == W.BANDS_MAX ? edge[W.BANDS_MAX] : 0;
        if (n == 0) b.bandEdge[0] = 0;

        b.nC = nc;
    }



    function _lay(
        W.Book memory b,
        W.Relay memory rl,
        Seg[] memory segs,
        uint256[] memory edge,
        bool[] memory cflag,
        uint256 n,
        uint256 pool,
        uint256 floor_,
        uint256 cShare,
        uint256 circ
    ) private pure returns (uint256, uint256) {
        uint256 cp = W._money(Math.mulDiv(pool, cShare, 10_000));
        (bool okb, uint256 backed) = Q.flatTokensForMoney(b.sqrtF, floor_, false);
        backed = W._ov(okb, backed);
        uint256 cap = circ;
        uint256 nc;
        uint256 nkk;
        uint256 l2;
        while (true) {
            uint256 xc;
            uint256 lc;
            (nc, xc, lc) = _mirror(b, b.sqrtP, cp, cap, false, segs, n, W.BANDS_MAX - 1);
            uint256 ktop = nc > 0 ? segs[n + nc - 1].lo : b.sqrtP;
            (nkk,, l2) = _mirror(b, ktop, pool - cp + lc, cap - xc, true, segs, n + nc, W.BANDS_MAX);
            uint256 fi;
            for (uint256 j = n; j < n + nc + nkk; ++j) {
                fi += segs[j].fIn;
            }
            if (fi <= floor_ || cap == 0) break;
            for (uint256 j = n; j < W.BANDS_MAX; ++j) {
                segs[j] = Seg(0, 0, 0, 0);
            }

            if (cap > backed) {
                cap = backed;
            } else {
                (bool oks, uint256 short) = Q.flatTokensForMoney(b.sqrtF, fi - floor_, true);
                uint256 sub = W._ov(oks, short) + nc + nkk + 1;
                cap = cap > sub ? cap - sub : 0;
            }
        }
        rl.nC = nc;
        rl.nK = nkk;
        if (n == 0 && nc + nkk > 0) edge[0] = b.sqrtP;
        for (uint256 j; j < nc + nkk; ++j) {
            Seg memory g = segs[n + j];
            edge[n + j + 1] = g.lo;
            cflag[n + j] = j < nc;
            if (j < nc) rl.laidC += g.money - g.fIn;
            else rl.laidK += g.money - g.fIn;
        }
        return (n + nc + nkk, l2);
    }
}
