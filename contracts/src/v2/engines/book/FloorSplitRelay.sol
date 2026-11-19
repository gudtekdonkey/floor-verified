// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IFloorAmm} from "../../../interfaces/IFloorAmm.sol";
import {FloorSqrtV2 as Q} from "../../math/FloorSqrtV2.sol";
import {FloorBookWalk as W} from "./FloorBookWalk.sol";
import {Math} from "@openzeppelin/contracts/utils/math/Math.sol";



library FloorSplitRelay {
    uint256 private constant U128 = type(uint128).max;




    struct Pots {
        uint256 c;
        uint256 k;
    }


    function buy(W.Book memory b, uint256 gross, uint256 minTokens, W.SplitRow memory row)
        internal
        pure
        returns (W.BookBuy memory r)
    {
        kpotUpgrade(b, row, W.circ(b, row));
        W.WalkUp memory w;
        (r, w) = W.buyWalk(b, gross, minTokens);
        if (!b.graduated) return r;
        uint256 circ = W.circ(b, row);
        Pots memory add;
        Pots memory take;

        if (w.nPieces != 0) {
            r.split = _split(b, row, w, circ);
            b.floor = W._money(b.floor + r.split.dF);
            b.sqrtF = r.split.sqrtFNew;
            add = Pots(r.split.cAdd, r.split.kAdd);
            take = Pots(r.split.cTake, r.split.kTake);
        }
        r.relay = _relay(b, add, take, circ);
    }


    function sell(W.Book memory b, uint256 tokens, uint256 minOut, W.SplitRow memory row)
        internal
        pure
        returns (W.BookSell memory r)
    {
        kpotUpgrade(b, row, W.circ(b, row));
        r = W.sellWalk(b, tokens, minOut);
        if (b.graduated) {
            Pots memory none;
            r.relay = _relay(b, none, none, W.circ(b, row));
        }
    }



    function _kpotFlags(W.Book memory b) private pure returns (bool) {
        if (b.kpot) return false;
        b.kpot = true;
        if (!b.graduated) return false;
        b.kAtF = b.ckAtF / 2;
        b.kFloorTokens = 0;

        for (uint256 i = b.nC; i < b.nBands; ++i) {
            uint256 prem = b.bandMoney[i] - W._min(b.bandF[i], b.bandMoney[i]);
            b.floor += b.bandMoney[i];
            b.ckAtF += prem;
            b.kAtF += prem;
            b.bandMoney[i] = 0;
            b.bandF[i] = 0;
        }
        b.nC = b.nBands;
        return true;
    }





    function kpotUpgrade(W.Book memory b, W.SplitRow memory row, uint256 circ) internal pure {
        row;
        if (!_kpotFlags(b)) return;
        Pots memory none;
        _relayAt(b, none, none, circ);
    }



    function _ceilBps(uint256 x, uint256 bps) private pure returns (uint256) {
        return Math.mulDiv(x, bps, 10_000, Math.Rounding.Ceil);
    }


    function _flatUp1(uint256 sx, uint256 n) private pure returns (uint256) {
        (bool ok, uint256 v) = Q.flatMoneyForTokens(sx, n, true);
        return W._ov(ok, v);
    }




    function _fNeed(W.SplitRow memory row, uint256 sf, uint256 hi, uint256 n, uint256 s0) private pure returns (uint256) {
        (bool ok, uint256 atF) = Q.flatMoneyForTokens(sf, n, true);
        atF = ok ? atF + s0 : U128;
        if (atF > U128) atF = U128;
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


    function cMoney(W.Book memory b) internal pure returns (uint256 m) {
        for (uint256 i; i < b.nC; ++i) {
            m += _sub0(b.bandMoney[i], b.bandF[i]);
        }
        m += b.ckAtF - b.kAtF;
    }


    function kMoney(W.Book memory b) internal pure returns (uint256) {
        return W.ckMoney(b) - cMoney(b);
    }

    function _sub0(uint256 a, uint256 x) private pure returns (uint256) {
        return a > x ? a - x : 0;
    }



    function _halves(uint256 x, uint256 cShare, uint256 gapC, uint256 gapK) private pure returns (uint256 c, uint256 k) {
        c = _ceilBps(x, cShare);

        if (c > gapC) c = gapC;
        else if (x - c > gapK) c = x - gapK;
        k = x - c;
    }


    function _forced(W.Split memory s, uint256 x, uint256 cShare) private pure {
        uint256 c = _ceilBps(x, cShare);
        s.cAdd += c;
        s.kAdd += x - c;
    }



    function _split(W.Book memory b, W.SplitRow memory row, W.WalkUp memory w, uint256 sNew)
        internal
        pure
        returns (W.Split memory s)
    {
        uint256 held_ = W.ckHeld(b);
        uint256 fr = W.fOwn(b);
        uint256 fClaimsNow = W.fClaims(b);
        uint256 c0 = cMoney(b);
        uint256 k0 = kMoney(b);
        uint256 sr = sNew;
        for (uint256 i; i < w.nPieces; ++i) sr -= w.pieces[i].tokens;
        uint256 f0 = fr;

        uint256 s0;
        {
            (bool oks, uint256 base) = Q.flatMoneyForTokens(b.sqrtF, sr + held_, true);
            if (oks && fr + fClaimsNow > base) s0 = fr + fClaimsNow - base;
        }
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
                uint256 need = _fNeed(row, b.sqrtF, pc.sqrtHi, sr + held_, s0);
                if (b.ranges[pc.range].kind != W.KIND_TAIL) topNeed = need;
                need = need > fr + fClaimsNow ? need - fr - fClaimsNow : 0;
                dF = W._min(cap, need);
            }
            fr += dF;
            uint256 rem = pc.money - dF;
            uint256 cs = row.cShareBps;
            if (row.theta[pc.range] >= 10_000) {

                _forced(s, rem, cs);
                continue;
            }

            uint256 gapC;
            uint256 gapK;
            {
                uint256 t = _ckTarget(row, pc.sqrtHi, sr);
                uint256 tc = _ceilBps(t, cs);
                if (tc > t) tc = t;
                uint256 hc = c0 + s.cAdd;
                uint256 hk = k0 + s.kAdd;
                gapC = tc > hc ? tc - hc : 0;
                gapK = t - tc > hk ? t - tc - hk : 0;
            }
            uint256 ck = W._min(rem, gapC + gapK);
            uint256 mm = rem - ck;
            (uint256 cc, uint256 kk) = _halves(ck, cs, gapC, gapK);
            uint256 capPpm = row.msCap[pc.range];
            if (capPpm > 0) {
                uint256 capm = Math.mulDiv(pc.money, capPpm, 1_000_000);
                if (mm > capm) {

                    _forced(s, mm - capm, cs);
                    mm = capm;
                }
            }
            s.cAdd += cc;
            s.kAdd += kk;
            s.ms += mm;
        }
        if (topNeed > fr + fClaimsNow) fr += _topUp(s, topNeed - fr - fClaimsNow, c0, k0);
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




    function _topUp(W.Split memory s, uint256 short, uint256 c0, uint256 k0) private pure returns (uint256 got) {
        if (c0 + k0 + s.cAdd + s.kAdd == 0) return 0;
        got = W._min(short, s.cAdd + s.kAdd);
        (uint256 c, uint256 k) = _halves(got, 5_000, s.cAdd, s.kAdd);
        s.cAdd -= c;
        s.kAdd -= k;
        uint256 a = W._min(short - got, s.ms);
        s.ms -= a;
        got += a;
        a = W._min(short - got, c0 + k0);
        (s.cTake, s.kTake) = _halves(a, 5_000, c0, k0);
        got += a;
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

            (Seg memory g, uint256 tok) = _kTry(sf, top, left);
            if (g.money > 0 && tok <= tokLeft) {
                tokLeft -= tok;
                left -= g.money - g.fIn;
                out[n0 + n++] = g;
            }
        }
        return (n, tokCap - tokLeft, left);
    }




    function _dustToF(W.Book memory b, uint256 i, uint256 f, bool isK) private pure {
        uint256 t = b.bandTokens[i];
        uint256 mine = t;
        if (f != 0) {
            (bool ok, uint256 c) = Q.flatTokensForMoney(f, b.bandFClaim[i], true);
            mine = W._min(W._ov(ok, c), t);
        }
        b.floorTokens += t;
        b.ckFloorTokens += t - mine;
        if (isK) b.kFloorTokens += t - mine;
    }


    struct Lay {
        Seg[] segs;
        uint256[] edge;
        uint256[] tok;
        uint256[] claim;
        uint256 n;
        uint256 nKept;
        uint256 cPool;
        uint256 kPool;
        uint256 floor_;
        bool kKept;
    }



    function _relay(W.Book memory b, Pots memory add, Pots memory take, uint256 circ)
        internal
        pure
        returns (W.Relay memory rl)
    {
        return _relayAt(b, add, take, circ);
    }


    function _relayAt(W.Book memory b, Pots memory add, Pots memory take, uint256 circ)
        private
        pure
        returns (W.Relay memory rl)
    {
        uint256 p = b.sqrtP;
        uint256 f = b.sqrtF;
        Lay memory y;
        y.segs = new Seg[](W.BANDS_MAX);
        y.edge = new uint256[](W.BANDS_MAX + 1);
        y.tok = new uint256[](W.BANDS_MAX);
        y.claim = new uint256[](W.BANDS_MAX);
        y.cPool = b.ckAtF - b.kAtF + add.c;
        y.kPool = b.kAtF + add.k;
        y.floor_ = b.floor - b.ckAtF;

        if (b.nBands > b.nC + 1) revert IFloorAmm.MathFailed(7);
        _dissolve(b, y, p, f);
        if (take.c > y.cPool || take.k > y.kPool) revert IFloorAmm.Overflow();
        y.cPool -= take.c;
        y.kPool -= take.k;
        bool room = p > f && f > 0 && !y.kKept;
        if (room && y.n > 0 && y.edge[y.n] > p) {
            y.segs[y.n] = Seg(p, y.edge[y.n], 0, 0);
            y.edge[y.n + 1] = p;
            ++y.n;
            y.nKept = y.n;
        }
        uint256 nTop = y.n;
        uint256 lc = y.cPool;
        uint256 lk = y.kPool;
        uint256 nc = y.nKept;
        if (room && y.n + 1 < W.BANDS_MAX) (lc, lk, nc) = _lay(b, rl, y, circ);

        uint256 fIn;
        for (uint256 i = nTop; i < y.n; ++i) {
            fIn += y.segs[i].fIn;
        }
        b.floor = y.floor_ - fIn + lc + lk;
        b.ckAtF = lc + lk;
        b.kAtF = lk;
        rl.atF = lc + lk;
        rl.kAtF = lk;
        uint256 n = y.n;
        b.nBands = n;
        for (uint256 i; i < W.BANDS_MAX; ++i) {
            bool live = i < n;
            b.bandEdge[i] = live || i == n ? y.edge[i] : 0;
            b.bandMoney[i] = live ? y.segs[i].money : 0;
            b.bandF[i] = live ? y.segs[i].fIn : 0;
            b.bandTokens[i] = live ? y.tok[i] : 0;
            b.bandFClaim[i] = live ? y.claim[i] : 0;
        }
        b.bandEdge[W.BANDS_MAX] = n == W.BANDS_MAX ? y.edge[W.BANDS_MAX] : 0;
        if (n == 0) b.bandEdge[0] = 0;

        b.nC = nc;
        rl.nC = nc;
        rl.nK = n - nc;
    }




    function _dissolve(W.Book memory b, Lay memory y, uint256 p, uint256 f) private pure {
        uint256 n;
        for (uint256 i; i < b.nBands; ++i) {
            uint256 lo = b.bandEdge[i + 1];
            uint256 hi = b.bandEdge[i];
            bool isK = i >= b.nC;
            bool holds = b.bandTokens[i] != 0 || b.bandFClaim[i] != 0;

            bool keepK = isK && holds && p < hi;
            uint256 klo = W._max(lo, p);
            if (!keepK) {
                uint256 fi = W._min(b.bandF[i], b.bandMoney[i]);
                if (isK) y.kPool += b.bandMoney[i] - fi;
                else y.cPool += b.bandMoney[i] - fi;
                y.floor_ += fi;
            }
            if (keepK || (!isK && hi > klo && holds)) {
                if (keepK) y.nKept = n;
                if (n > 0 && y.edge[n] != hi) {
                    y.segs[n] = Seg(hi, y.edge[n], 0, 0);
                    y.edge[n + 1] = hi;
                    ++n;
                    if (keepK) y.nKept = n;
                }
                if (keepK) klo = lo;
                y.edge[n] = hi;
                y.segs[n] = keepK ? Seg(lo, hi, b.bandMoney[i], b.bandF[i]) : Seg(klo, hi, 0, 0);
                y.tok[n] = b.bandTokens[i];
                y.claim[n] = b.bandFClaim[i];
                y.edge[n + 1] = klo;
                if (keepK) y.kKept = true;
                ++n;
            } else if (b.bandTokens[i] != 0) {
                _dustToF(b, i, f, isK);
            }
        }
        y.n = n;
        if (!y.kKept) y.nKept = n;
    }



    function _kPiece(uint256 sf, uint256 top, uint256 left, uint256 tokLeft) private pure returns (Seg memory g) {
        if (top <= sf) return g;

        uint256 l = left;
        for (uint256 k; k < W.CUT_NUDGES + 2 && l != 0; ++k) {
            uint256 tok;
            (g, tok) = _kTry(sf, top, l);
            if (tok <= tokLeft) return g;
            l = k == 0 ? Math.mulDiv(left, tokLeft, tok) : l - 1;
        }
        return Seg(0, 0, 0, 0);
    }


    function _kTry(uint256 sf, uint256 top, uint256 left) private pure returns (Seg memory g, uint256 tok) {
        g = _absorb(sf, top, left);
        if (g.money > 0) {
            (bool okl, uint256 lg) = Q.liquidityForMoney(g.lo, g.hi, g.money);
            (bool okt, uint256 tg) = Q.tokensBetween(W._ov(okl, lg), g.lo, g.hi, true);
            tok = W._ov(okt, tg);
        }
    }




    function _lay(W.Book memory b, W.Relay memory rl, Lay memory y, uint256 circ)
        private
        pure
        returns (uint256 lc, uint256 lk, uint256)
    {
        uint256 n = y.n;
        Seg[] memory segs = y.segs;
        (bool okb, uint256 backed) = Q.flatTokensForMoney(b.sqrtF, y.floor_, false);
        backed = W._ov(okb, backed);
        uint256 cap = circ;
        uint256 nc;
        uint256 nk;
        while (true) {
            uint256 xc;
            (nc, xc, lc) = _mirror(b, b.sqrtP, y.cPool, cap, false, segs, n, W.BANDS_MAX - 1);
            uint256 ktop = nc > 0 ? segs[n + nc - 1].lo : b.sqrtP;
            Seg memory g = _kPiece(b.sqrtF, ktop, y.kPool, cap - xc);
            nk = g.money > 0 ? 1 : 0;
            lk = y.kPool;
            if (nk == 1) {
                segs[n + nc] = g;
                lk -= g.money - g.fIn;
            }
            uint256 fi;
            for (uint256 j = n; j < n + nc + nk; ++j) {
                fi += segs[j].fIn;
            }
            if (fi <= y.floor_ || cap == 0) break;
            for (uint256 j = n; j < W.BANDS_MAX; ++j) {
                segs[j] = Seg(0, 0, 0, 0);
            }

            if (cap > backed) {
                cap = backed;
            } else {
                (bool oks, uint256 short) = Q.flatTokensForMoney(b.sqrtF, fi - y.floor_, true);
                uint256 sub = W._ov(oks, short) + nc + 2;
                cap = cap > sub ? cap - sub : 0;
            }
        }
        if (n == 0 && nc + nk > 0) y.edge[0] = b.sqrtP;
        for (uint256 j; j < nc + nk; ++j) {
            Seg memory g = segs[n + j];
            y.edge[n + j + 1] = g.lo;
            if (j < nc) rl.laidC += g.money - g.fIn;
            else rl.laidK += g.money - g.fIn;
        }
        y.n = n + nc + nk;
        return (lc, lk, n + nc);
    }
}
