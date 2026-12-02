// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IFloorAmm} from "../../../interfaces/IFloorAmm.sol";
import {FloorSqrtV2 as Q} from "../../math/FloorSqrtV2.sol";
import {FloorFeesV2 as Fees} from "../../math/FloorFeesV2.sol";
import {BANDS_MAX as BANDS} from "../../FloorBandsV2.sol";
import {FloorWideV2 as Wd} from "../../math/FloorWideV2.sol";






library FloorBookWalk {
    uint256 internal constant RANGES_MAX = 48;
    uint256 internal constant BANDS_MAX = BANDS;
    uint256 internal constant PIECES_MAX = 48;
    uint256 internal constant MAX_WALK_STEPS = 24;

    uint256 internal constant CUT_NUDGES = 8;
    uint256 internal constant KIND_BONDING = 0;
    uint256 internal constant KIND_TAIL = 5;
    uint8 internal constant ERR_BOOK_EMPTY = 5;

    uint256 private constant U64 = type(uint64).max;
    uint256 private constant U128 = type(uint128).max;


    uint256 private constant P_BAND = 1 << 16;
    uint256 private constant P_FLOOR = 3 << 16;
    uint256 private constant NONE = type(uint256).max;

    struct Range {
        uint256 sqrtA;
        uint256 sqrtB;
        uint256 tokens;
        uint256 askLeft;
        uint256 back;
        uint256 place;
        uint256 kind;
    }

    struct Book {
        uint256 sqrtP;
        uint256 sqrtF;
        uint256 sqrtLMax;
        uint256 floor;
        uint256 floorTokens;
        uint256 nBands;
        uint256[BANDS_MAX + 1] bandEdge;
        uint256[BANDS_MAX] bandMoney;
        uint256[BANDS_MAX] bandTokens;

        uint256 nC;
        uint256[BANDS_MAX] bandF;
        uint256[BANDS_MAX] bandFClaim;
        uint256 ckAtF;
        uint256 ckFloorTokens;

        bool kpot;
        uint256 kAtF;
        uint256 kFloorTokens;

        uint256 kKept;
        uint32[5] feePpm;
        bool graduated;
        uint256 nRanges;
        Range[] ranges;


        uint32[5] feeStartPpm;
        uint256 sqrtFeeA;
        uint256 sqrtFeeB;
    }



    struct SplitRow {
        uint256 phiBps;
        uint256 ckBps;
        uint256 wcBps;
        uint256 cShareBps;
        uint256 msClass;
        uint256 platformMsBps;
        uint256 floorMsBps;
        uint256 supply;
        uint256 dead;
        uint16[] psi;
        uint16[] theta;
        uint32[] msCap;
    }


    struct Piece {
        uint256 sqrtLo;
        uint256 sqrtHi;
        uint256 money;
        uint256 tokens;
        uint256 range;
    }


    struct Split {
        uint256 dF;
        uint256 cAdd;
        uint256 kAdd;
        uint256 cTake;
        uint256 kTake;
        uint256 ms;
        uint256[4] booked;
        uint256 sqrtFNew;
    }


    struct Relay {
        uint256 nC;
        uint256 nK;
        uint256 laidC;
        uint256 laidK;
        uint256 atF;
        uint256 kAtF;


        uint256 merges;
    }

    struct WalkUp {
        Piece[] pieces;
        uint256 nPieces;
        uint256 money;
        uint256 tokens;
        uint256 fromResale;
        uint256 fromFirst;
        uint256 steps;
        bool budgetHit;
        bool graduatedNow;
        uint256 bondingMoney;
    }

    struct WalkDown {
        uint256 tokens;
        uint256 money;
        uint256 fromF;
        uint256 fromK;
        uint256 fromC;
        uint256 fromPlace;
        uint256 steps;
        bool budgetHit;
    }


    struct BookBuy {
        uint256 gross;
        uint256 net;
        uint256 refund;
        uint256 tokens;
        uint256[5] fees;
        uint256 fromResale;
        uint256 fromFirst;
        uint256 steps;
        bool budgetHit;
        bool graduatedNow;
        uint256 sqrtBefore;
        uint256 sqrtAfter;
        uint256 bondingMoney;
        Split split;
        Relay relay;
    }


    struct BookSell {
        uint256 tokensIn;
        uint256 unfilled;
        uint256 gross;
        uint256[5] fees;
        uint256 out;
        uint256 steps;
        uint256 sqrtBefore;
        uint256 sqrtAfter;
        uint256 fromF;
        uint256 fromK;
        uint256 fromC;
        uint256 fromPlace;
        Relay relay;
    }



    function _ov(bool ok, uint256 v) internal pure returns (uint256) {
        if (!ok) revert IFloorAmm.Overflow();
        return v;
    }


    function _money(uint256 x) internal pure returns (uint256) {
        if (x > U128) revert IFloorAmm.Overflow();
        return x;
    }

    function _min(uint256 a, uint256 b) internal pure returns (uint256) {
        return a < b ? a : b;
    }

    function _max(uint256 a, uint256 b) internal pure returns (uint256) {
        return a > b ? a : b;
    }

    function liquidity(Range memory r) internal pure returns (bool, uint256) {
        return Q.liquidityForTokens(r.sqrtA, r.sqrtB, r.tokens);
    }

    function held(Range memory r) internal pure returns (uint256) {
        return r.askLeft + r.back;
    }



    function _cpUp(uint256 l, uint256 p, uint256 hi, uint256 rem, uint256 heldT, bool allAtTop)
        private
        pure
        returns (uint256, uint256, uint256)
    {
        if (heldT == 0 || p >= hi || l == 0) return (0, 0, p);


        (bool ok, uint256 qFull) = Q.moneyBetween(l, p, hi, true);
        uint256 p2;
        uint256 q;
        if (ok && rem >= qFull) {
            (p2, q) = (hi, qFull);
        } else {
            (bool ok2, uint256 pm) = Q.sqrtAfterMoney(l, p, rem);
            p2 = _min(_ov(ok2, pm), hi);
            (bool ok3, uint256 qq) = Q.moneyBetween(l, p, p2, true);
            q = _ov(ok3, qq);
        }
        if (p2 <= p) return (0, 0, p);
        (bool ok4, uint256 t) = Q.tokensBetween(l, p, p2, false);
        uint256 dt = _min(_ov(ok4, t), heldT);
        if (allAtTop && p2 == hi) dt = heldT;
        if (dt == 0) return (0, 0, p);
        return (dt, _money(q), p2);
    }


    function _cpDown(uint256 l, uint256 lo, uint256 p, uint256 rem, uint256 heldM)
        private
        pure
        returns (uint256, uint256, uint256)
    {
        if (heldM == 0 || p <= lo || l == 0) return (0, 0, p);
        (bool ok, uint256 xFull) = Q.tokensBetween(l, lo, p, true);
        xFull = _ov(ok, xFull);
        uint256 p2;
        uint256 dx;
        if (rem >= xFull) {
            (p2, dx) = (lo, xFull);
        } else {
            (bool ok2, uint256 pa) = Q.sqrtAfterTokens(l, p, rem);
            p2 = _max(_ov(ok2, pa), lo);
            if (p2 >= p) return (0, 0, p);
            (bool ok3, uint256 t) = Q.tokensBetween(l, p2, p, true);
            dx = _min(_ov(ok3, t), rem);
        }
        (bool ok4, uint256 m) = Q.moneyBetween(l, p2, p, false);
        uint256 q = _min(_ov(ok4, m), heldM);
        if (q == 0) return (0, 0, p);
        return (dx, q, p2);
    }


    function _takePlace(Range memory r, uint256 q) private pure {
        r.place -= q;
    }



    function _nPieces(Book memory b) private pure returns (uint256) {
        return b.nRanges + b.nBands + (b.sqrtF != 0 ? 1 : 0);
    }


    function _piece(Book memory b, uint256 k) private pure returns (uint256) {
        if (k < b.nRanges) return k;
        k -= b.nRanges;
        if (k < b.nBands) return P_BAND + k;
        return P_FLOOR;
    }

    function _cpEdges(Book memory b, uint256 pc) private pure returns (uint256 lo, uint256 hi) {
        if (pc < P_BAND) {
            Range memory r = b.ranges[pc];
            return (_max(r.sqrtA, b.sqrtLMax), r.sqrtB);
        }
        if (pc < P_FLOOR) {
            uint256 i = pc - P_BAND;
            return (b.bandEdge[i + 1], b.bandEdge[i]);
        }
        return (b.sqrtF, b.sqrtF);
    }

    function _tokensOf(Book memory b, uint256 pc) private pure returns (uint256) {
        if (pc < P_BAND) return held(b.ranges[pc]);
        if (pc < P_FLOOR) return b.bandTokens[pc - P_BAND];
        return b.floorTokens;
    }

    function _moneyOf(Book memory b, uint256 pc) private pure returns (uint256) {
        if (pc < P_BAND) return b.ranges[pc].place;
        if (pc < P_FLOOR) return b.bandMoney[pc - P_BAND];
        return b.floor;
    }

    function _isFlat(Book memory b, uint256 pc) private pure returns (bool) {
        if (pc < P_BAND) return b.ranges[pc].sqrtA == b.ranges[pc].sqrtB;
        return pc == P_FLOOR;
    }


    function _flatCanBuy(uint256 s, uint256 money) private pure returns (bool) {
        if (money == 0) return false;
        (bool ok, uint256 t) = Q.flatTokensForMoney(s, money, false);
        if (!ok || t < 1) return false;
        (bool ok2, uint256 q) = Q.flatMoneyForTokens(s, t, false);
        return ok2 && q > 0;
    }



    function _flatBids(Book memory b, uint256 i) private pure returns (bool) {
        Range memory r = b.ranges[i];
        return r.sqrtA == r.sqrtB && r.sqrtA >= b.sqrtLMax && _flatCanBuy(r.sqrtA, r.place);
    }

    function _floorBids(Book memory b) private pure returns (bool) {
        return b.sqrtF != 0 && _flatCanBuy(b.sqrtF, b.floor);
    }

    function _flatS(Book memory b, uint256 pc) private pure returns (uint256) {
        if (pc < P_BAND) return b.ranges[pc].sqrtA;
        return b.sqrtF;
    }


    function moneyHeld(Book memory b) internal pure returns (uint256 t) {
        t = b.floor;
        for (uint256 i; i < b.nBands; ++i) t += b.bandMoney[i];
        for (uint256 i; i < b.nRanges; ++i) t += b.ranges[i].place;
    }


    function tokensHeld(Book memory b) internal pure returns (uint256 t) {
        t = b.floorTokens;
        for (uint256 i; i < b.nBands; ++i) t += b.bandTokens[i];
        for (uint256 i; i < b.nRanges; ++i) t += held(b.ranges[i]);
    }


    function forSale(Book memory b) internal pure returns (uint256 t) {
        for (uint256 i; i < b.nRanges; ++i) t += b.ranges[i].askLeft;
    }


    function boughtBack(Book memory b) internal pure returns (uint256 t) {
        for (uint256 i; i < b.nRanges; ++i) t += b.ranges[i].back;
        t += b.floorTokens;
        for (uint256 i; i < b.nBands; ++i) t += b.bandTokens[i];
    }


    function fOwn(Book memory b) internal pure returns (uint256 t) {
        t = b.floor - b.ckAtF;
        for (uint256 i; i < b.nBands; ++i) t += b.bandF[i];
    }


    function fClaims(Book memory b) internal pure returns (uint256 t) {
        for (uint256 i; i < b.nBands; ++i) t += b.bandFClaim[i];
    }


    function ckMoney(Book memory b) internal pure returns (uint256 t) {
        t = b.ckAtF;
        for (uint256 i; i < b.nBands; ++i) t += b.bandMoney[i] - b.bandF[i];
    }


    function ckHeld(Book memory b) internal pure returns (uint256 t) {
        t = b.ckFloorTokens;
        for (uint256 i; i < b.nBands; ++i) t += b.bandTokens[i];
    }


    function kSeg(Book memory b) internal pure returns (bool, uint256) {
        return (b.kpot && b.nBands == b.nC + 1, b.nC);
    }


    function isK(Book memory b, uint256 j) internal pure returns (bool) {
        return j >= b.nC || (b.kKept >> j) & 1 != 0;
    }


    function cMoney(Book memory b) internal pure returns (uint256 t) {
        t = b.ckAtF - b.kAtF;
        for (uint256 i; i < b.nC; ++i) if (!isK(b, i)) t += b.bandMoney[i] - b.bandF[i];
    }


    function kMoney(Book memory b) internal pure returns (uint256) {
        return ckMoney(b) - cMoney(b);
    }


    function cHeld(Book memory b) internal pure returns (uint256 t) {
        t = b.ckFloorTokens - b.kFloorTokens;
        for (uint256 i; i < b.nC; ++i) if (!isK(b, i)) t += b.bandTokens[i];
    }


    function kHeld(Book memory b) internal pure returns (uint256) {
        return ckHeld(b) - cHeld(b);
    }


    function kHolds(Book memory b) internal pure returns (bool) {
        for (uint256 i; i < b.nBands; ++i) if (isK(b, i) && (b.bandTokens[i] > 0 || b.bandFClaim[i] > 0)) return true;
        return false;
    }


    function bidMoney(Book memory b) internal pure returns (uint256 t) {
        t = b.floor;
        for (uint256 i; i < b.nBands; ++i) t += b.bandMoney[i];
    }


    function _flatUp(Book memory b) private pure returns (uint256) {
        uint256 p = b.sqrtP;
        if (b.sqrtF != 0 && b.sqrtF == p && b.floorTokens > 0) return P_FLOOR;
        for (uint256 i; i < b.nRanges; ++i) {
            Range memory r = b.ranges[i];
            if (r.sqrtA == r.sqrtB && r.sqrtA == p && held(r) > 0) return i;
        }
        return NONE;
    }


    function _flatDown(Book memory b) private pure returns (uint256) {
        uint256 p = b.sqrtP;
        for (uint256 i = b.nRanges; i > 0; --i) {
            if (b.ranges[i - 1].sqrtA == p && _flatBids(b, i - 1)) return i - 1;
        }
        if (b.sqrtF == p && _floorBids(b)) return P_FLOOR;
        return NONE;
    }


    function _cpPieceUp(Book memory b) private pure returns (uint256) {
        uint256 p = b.sqrtP;
        uint256 n = _nPieces(b);
        for (uint256 k; k < n; ++k) {
            uint256 pc = _piece(b, k);
            (uint256 lo, uint256 hi) = _cpEdges(b, pc);
            if (!_isFlat(b, pc) && lo < hi && lo <= p && p < hi && _tokensOf(b, pc) > 0) return pc;
        }
        return NONE;
    }


    function _cpPieceDown(Book memory b) private pure returns (uint256) {
        uint256 p = b.sqrtP;
        uint256 n = _nPieces(b);
        for (uint256 k; k < n; ++k) {
            uint256 pc = _piece(b, k);
            (uint256 lo, uint256 hi) = _cpEdges(b, pc);
            if (pc >= P_BAND && pc < P_FLOOR && lo < hi && lo < p && p <= hi && _moneyOf(b, pc) > 0) return pc;
        }
        return NONE;
    }


    function _nextUp(Book memory b) private pure returns (uint256 best) {
        best = NONE;
        uint256 p = b.sqrtP;
        uint256 n = _nPieces(b);
        for (uint256 k; k < n; ++k) {
            uint256 pc = _piece(b, k);
            if (_tokensOf(b, pc) == 0) continue;
            uint256 s;
            if (_isFlat(b, pc)) {
                s = _flatS(b, pc);
            } else {
                (uint256 lo, uint256 hi) = _cpEdges(b, pc);
                if (lo >= hi) continue;
                s = lo;
            }
            if (s > p && s < best) best = s;
        }
    }


    function _nextDown(Book memory b) private pure returns (bool found, uint256 best) {
        uint256 p = b.sqrtP;
        uint256 n = _nPieces(b);
        for (uint256 k; k < n; ++k) {
            uint256 pc = _piece(b, k);
            uint256 s;
            if (pc == P_FLOOR) {
                if (!_floorBids(b)) continue;
                s = b.sqrtF;
            } else if (_isFlat(b, pc)) {
                if (!_flatBids(b, pc)) continue;
                s = b.ranges[pc].sqrtA;
            } else {
                (uint256 lo, uint256 hi) = _cpEdges(b, pc);
                if (lo >= hi || _moneyOf(b, pc) == 0) continue;
                s = hi;
            }
            if (s < p && (!found || s > best)) (found, best) = (true, s);
        }
    }


    function _lUp(Book memory b, uint256 pc, uint256 hi) private pure returns (uint256) {
        if (pc < P_BAND) {
            (bool ok, uint256 l) = liquidity(b.ranges[pc]);
            return _ov(ok, l);
        }
        (bool ok2, uint256 l2) = Q.liquidityForTokens(b.sqrtP, hi, _tokensOf(b, pc));
        return _ov(ok2, l2);
    }


    function _lDown(Book memory b, uint256 pc, uint256 lo) private pure returns (uint256) {
        if (pc < P_BAND) {
            (bool ok, uint256 l) = liquidity(b.ranges[pc]);
            return _ov(ok, l);
        }
        (bool ok2, uint256 l2) = Q.liquidityForMoney(lo, b.sqrtP, _moneyOf(b, pc));
        return _ov(ok2, l2);
    }

    function _graduate(Book memory b) private pure returns (uint256 raised) {
        Range memory r = b.ranges[0];
        raised = r.place;
        b.floor = _money(b.floor + r.place);
        r.place = 0;
        b.sqrtF = r.sqrtA;
        if (r.sqrtA > b.sqrtLMax) b.sqrtLMax = r.sqrtA;
        b.graduated = true;
    }


    function sqrtT0(Book memory b) internal pure returns (uint256) {
        for (uint256 i = b.nRanges; i > 0; --i) {
            if (b.ranges[i - 1].kind == KIND_TAIL) return b.ranges[i - 1].sqrtA;
        }
        return Q.SQRT_TAIL_END;
    }






    function walkUpFrom(Book memory b, uint256 budget, WalkUp memory w, Fees.Acc memory acc) internal pure {
        w.budgetHit = false;
        uint256 rem = budget;
        while (rem > 0) {
            if (w.steps == MAX_WALK_STEPS) {
                w.budgetHit = true;
                break;
            }
            w.steps += 1;
            uint256 pc = _flatUp(b);
            if (pc != NONE) {
                bool stop;
                (stop, rem) = _flatUpStep(b, pc, rem, w, acc);
                if (stop) break;
                continue;
            }
            pc = _cpPieceUp(b);
            if (pc != NONE) {
                (, uint256 hi) = _cpEdges(b, pc);
                uint256 l = _lUp(b, pc, hi);
                bool moved;
                if (pc < P_BAND) {
                    (moved, rem) = _rangeUp(b, pc, l, hi, rem, w, acc);
                } else {
                    (uint256 dt, uint256 q, uint256 p2) = _cpUp(l, b.sqrtP, hi, rem, _tokensOf(b, pc), true);
                    if (dt > 0) {
                        _bandBuyBack(b, pc - P_BAND, dt, q);
                        b.sqrtP = p2;
                        rem -= q;
                        w.money += q;
                        w.tokens += dt;
                        w.fromResale += dt;
                        _charge(b, acc, q);
                    }
                    moved = dt > 0;
                }
                if (b.sqrtP == hi) continue;
                if (!moved && rem > 0) {


                    if (_noWholeToken(l, b.sqrtP, hi)) {
                        if (pc < P_BAND) {
                            bool stop;
                            (stop, rem) = _sliver(b, pc, l, hi, rem, w, acc);
                            if (stop) break;
                        }
                        b.sqrtP = hi;
                        continue;
                    }
                }
                if (!moved || rem == 0 || _tokensOf(b, pc) > 0) break;
                continue;
            }
            uint256 s2 = _nextUp(b);
            if (s2 == NONE) break;
            b.sqrtP = s2;
        }
    }



    function _flatUpStep(Book memory b, uint256 pc, uint256 rem, WalkUp memory w, Fees.Acc memory acc)
        private
        pure
        returns (bool, uint256)
    {
        uint256 s = _flatS(b, pc);
        (bool ok, uint256 can) = Q.flatTokensForMoney(s, rem, false);
        uint256 take = _min(_ov(ok, can), _tokensOf(b, pc));
        if (take == 0) return (true, rem);
        (bool ok2, uint256 c) = Q.flatMoneyForTokens(s, take, true);
        uint256 cost = _money(_ov(ok2, c));
        rem -= cost;
        w.money += cost;
        _charge(b, acc, cost);
        w.tokens += take;
        if (pc == P_FLOOR) {

            _floorBuyBack(b, cost, take);
            b.floorTokens -= take;
            b.floor += cost;
            w.fromResale += take;
        } else {
            Range memory r = b.ranges[pc];
            uint256 tb = _min(take, r.back);
            uint256 costB = cost;
            if (tb != take) {
                (bool ok3, uint256 cb) = Q.flatMoneyForTokens(s, tb, true);
                costB = _money(_ov(ok3, cb));
            }
            r.back -= tb;
            r.askLeft -= take - tb;
            if (r.kind == KIND_BONDING) r.place += cost;
            else {
                if (s > b.sqrtLMax) b.sqrtLMax = s;
                _piece1(w, r, s, s, cost - costB, take - tb, pc);
            }
            w.fromResale += tb;
            w.fromFirst += take - tb;
            if (r.kind == KIND_BONDING && held(r) == 0 && !b.graduated) {
                w.bondingMoney = _graduate(b);
                w.graduatedNow = true;
            }
        }
        return (_tokensOf(b, pc) > 0, rem);
    }




    function _floorBuyBack(Book memory b, uint256 cost, uint256 take) private pure {
        uint256 ft0 = b.floorTokens;
        uint256 xe = b.ckFloorTokens;
        if (xe == 0) return;
        uint256 back = Wd.mulDiv(cost, xe, ft0, false);

        uint256 gone = Wd.mulDiv(take, xe, ft0, true);
        uint256 xk = b.kFloorTokens;
        if (xk != 0) {
            b.kAtF += Wd.mulDiv(back, xk, xe, false);

            b.kFloorTokens = xk - _min(Wd.mulDiv(gone, xk, xe, true), gone);
        }
        b.ckAtF += back;
        b.ckFloorTokens = xe - gone;
    }



    function _piece1(WalkUp memory w, Range memory r, uint256 lo, uint256 hi, uint256 money, uint256 tokens, uint256 i)
        private
        pure
    {
        if (r.kind == KIND_BONDING) return;
        uint256 n = w.nPieces;
        if (n > 0 && w.pieces[n - 1].range == i) {
            Piece memory p = w.pieces[n - 1];
            p.sqrtHi = hi;
            p.money = _money(p.money + money);
            p.tokens += tokens;
            return;
        }
        w.pieces[w.nPieces++] = Piece(lo, hi, money, tokens, i);
    }



    function _sliver(Book memory b, uint256 i, uint256 l, uint256 hi, uint256 rem, WalkUp memory w, Fees.Acc memory acc)
        private
        pure
        returns (bool, uint256)
    {
        (bool ok, uint256 q0) = Q.moneyBetween(l, b.sqrtP, hi, true);
        uint256 q = _ov(ok, q0);
        if (q > rem) return (true, rem);
        _piece1(w, b.ranges[i], b.sqrtP, hi, q, 0, i);
        rem -= q;
        w.money += q;
        _charge(b, acc, q);
        if (hi > b.sqrtLMax) b.sqrtLMax = hi;
        return (false, rem);
    }


    function _bandBuyBack(Book memory b, uint256 i, uint256 t, uint256 q) private pure {
        uint256 tok0 = b.bandTokens[i];
        uint256 claim = b.bandFClaim[i];
        if (claim != 0 && tok0 != 0) {
            uint256 r = _min(q, _min(claim, Wd.mulDiv(claim, t, tok0, true)));
            b.bandF[i] += r;
            b.bandFClaim[i] = claim - r;
        }
        b.bandTokens[i] = tok0 - t;
        b.bandMoney[i] += q;
    }


    function _noWholeToken(uint256 l, uint256 p, uint256 hi) private pure returns (bool) {
        (bool ok, uint256 t) = Q.tokensBetween(l, p, hi, false);
        return _ov(ok, t) == 0;
    }


    function _rangeUp(Book memory b, uint256 i, uint256 l, uint256 hi, uint256 rem, WalkUp memory w, Fees.Acc memory acc)
        private
        pure
        returns (bool moved, uint256)
    {
        Range memory r = b.ranges[i];
        if (rem > 0 && b.sqrtP < hi) {
            uint256 p0 = b.sqrtP;
            (uint256 dt2, uint256 q2, uint256 p3) = _cpUp(l, p0, hi, rem, r.askLeft, false);
            if (dt2 > 0) {
                r.askLeft -= dt2;
                b.sqrtP = p3;
                if (p3 > b.sqrtLMax) b.sqrtLMax = p3;
                rem -= q2;
                w.money += q2;
                w.tokens += dt2;
                w.fromFirst += dt2;
                moved = true;
                _piece1(w, r, p0, p3, q2, dt2, i);
                _charge(b, acc, q2);
            }
        }
        return (moved, rem);
    }





    function walkDown(Book memory b, uint256 tokens, Fees.Acc memory acc) internal pure returns (WalkDown memory w) {
        uint256 rem = tokens;
        while (rem > 0) {
            if (w.steps == MAX_WALK_STEPS) {
                w.budgetHit = true;
                break;
            }
            w.steps += 1;
            uint256 pc = _flatDown(b);
            if (pc != NONE) {
                uint256 take = _flatDownStep(b, pc, rem, w, acc);
                if (take == 0) break;
                rem -= take;
                continue;
            }
            pc = _cpPieceDown(b);
            if (pc != NONE) {
                (uint256 lo,) = _cpEdges(b, pc);
                uint256 l = _lDown(b, pc, lo);
                (uint256 dx, uint256 q, uint256 p2) = _cpDown(l, lo, b.sqrtP, rem, _moneyOf(b, pc));
                if (dx == 0) {


                    (bool okAll, uint256 mAll) = Q.moneyBetween(l, lo, b.sqrtP, false);
                    if (_ov(okAll, mAll) == 0) {
                        (bool f5, uint256 s5) = _nextDown(b);
                        if (!f5) break;
                        b.sqrtP = s5;
                        continue;
                    }
                    break;
                }
                q = _sellToSegment(b, w, pc - P_BAND, q, dx, p2 == lo);
                b.sqrtP = p2;
                rem -= dx;
                w.tokens += dx;
                w.money += q;
                _charge(b, acc, q);
                if (p2 == lo || _moneyOf(b, pc) == 0) {
                    if (p2 != lo) {

                        (bool f3, uint256 s3) = _nextDown(b);
                        if (!f3) break;
                        b.sqrtP = s3;
                    }
                    continue;
                }
                break;
            }
            (bool f4, uint256 s4) = _nextDown(b);
            if (!f4) break;
            b.sqrtP = s4;
        }
    }



    function _flatDownStep(Book memory b, uint256 pc, uint256 rem, WalkDown memory w, Fees.Acc memory acc)
        private
        pure
        returns (uint256 take)
    {
        uint256 s = _flatS(b, pc);
        uint256 money = _moneyOf(b, pc);
        (bool ok, uint256 can) = Q.flatTokensForMoney(s, money, false);
        take = _min(_ov(ok, can), rem);
        uint256 q;
        if (take != 0) {
            (bool ok2, uint256 m) = Q.flatMoneyForTokens(s, take, false);
            q = _min(_ov(ok2, m), money);
        }
        if (q == 0) return 0;
        w.tokens += take;
        w.money += q;
        _charge(b, acc, q);
        if (pc == P_FLOOR) {
            _sellToFloor(b, w, q, take);
        } else {
            Range memory r = b.ranges[pc];
            _takePlace(r, q);
            r.back += take;
            w.fromPlace += q;
        }
    }




    function _sellToFloor(Book memory b, WalkDown memory w, uint256 q, uint256 take) private pure {
        uint256 ce = _min(q, b.ckAtF - b.kAtF);
        uint256 ke = _min(q - ce, b.kAtF);
        uint256 xc;
        if (ce != 0) {
            (bool okc, uint256 t) = Q.flatTokensForMoney(b.sqrtF, ce, false);
            xc = _min(_ov(okc, t), take);
        }
        uint256 xk;
        if (ke != 0) {
            (bool okk, uint256 t) = Q.flatTokensForMoney(b.sqrtF, ke, false);
            xk = _min(_ov(okk, t), take - xc);
        }
        b.ckAtF -= ce + ke;
        b.kAtF -= ke;
        b.ckFloorTokens += xc + xk;
        b.kFloorTokens += xk;
        b.floor -= q;
        b.floorTokens += take;
        w.fromF += q;
    }




    function _sellToSegment(Book memory b, WalkDown memory w, uint256 i, uint256 q, uint256 dx, bool atBottom)
        private
        pure
        returns (uint256)
    {
        (bool okf, uint256 fv) = Q.flatMoneyForTokens(b.sqrtF, dx, false);
        uint256 dF = _min(q, _min(b.bandF[i], _ov(okf, fv)));
        q = _min(q, b.bandMoney[i] - b.bandF[i] + dF);
        b.bandF[i] -= dF;
        b.bandFClaim[i] += dF;
        b.bandMoney[i] -= q;
        b.bandTokens[i] += dx;
        if (!isK(b, i)) w.fromC += q;
        else w.fromK += q;
        if (atBottom && b.bandMoney[i] > 0) {
            b.floor += b.bandMoney[i];
            uint256 rest = b.bandMoney[i] - b.bandF[i];
            b.ckAtF += rest;
            if (b.kpot && isK(b, i)) b.kAtF += rest;
            b.bandMoney[i] = 0;
            b.bandF[i] = 0;
        }
        return q;
    }




    function feesNow(Book memory b) internal pure returns (uint32[5] memory) {
        return feesAt(b, b.sqrtP);
    }



    function feesAt(Book memory b, uint256 sqrtP) internal pure returns (uint32[5] memory) {
        if (!b.graduated) return Fees.pregrad();
        return Fees.ppmAt(b.feePpm, b.feeStartPpm, b.sqrtFeeA, b.sqrtFeeB, sqrtP);
    }


    function _feesNowMemo(Book memory b, Fees.Acc memory acc) private pure returns (uint32[5] memory) {
        if (!b.graduated) return Fees.pregrad();
        return Fees.ppmAtMemo(b.feePpm, b.feeStartPpm, b.sqrtFeeA, b.sqrtFeeB, b.sqrtP, acc);
    }


    function _feeAcc(Book memory b) private pure returns (Fees.Acc memory acc) {
        acc.pre = _feesNowMemo(b, acc);
    }


    function _charge(Book memory b, Fees.Acc memory acc, uint256 q) private pure {
        if (q > 0) Fees.add(acc, q, _feesNowMemo(b, acc));
    }

    function _same(uint32[5] memory x, uint32[5] memory y) private pure returns (bool) {
        for (uint256 i; i < 5; ++i) {
            if (x[i] != y[i]) return false;
        }
        return true;
    }




    function _buyWalk(Book memory b, uint256 gross, uint256 budget, Fees.Acc memory acc)
        private
        pure
        returns (WalkUp memory w)
    {
        uint32[5] memory ppm = acc.pre;
        w.pieces = new Piece[](PIECES_MAX);
        walkUpFrom(b, budget, w, acc);
        uint32[5] memory c = Fees.cheaper(ppm, _feesNowMemo(b, acc));
        if (!_same(c, ppm) && w.tokens > 0) {

            (, uint256 t0) = Fees.accLegs(acc);
            uint256 spent = w.money + t0;
            if (spent > gross) revert IFloorAmm.Overflow();
            uint256 budget2 = Fees.netFromGross(gross - spent, c);
            if (budget2 > 0) walkUpFrom(b, budget2, w, acc);
        }
    }





    function circ(Book memory b, SplitRow memory row) internal pure returns (uint256) {
        uint256 out = forSale(b) + boughtBack(b) + row.dead;
        return row.supply > out ? row.supply - out : 0;
    }



    function buyWalk(Book memory b, uint256 gross, uint256 minTokens)
        internal
        pure
        returns (BookBuy memory r, WalkUp memory w)
    {
        Fees.Acc memory acc = _feeAcc(b);
        uint256 budget = Fees.netFromGross(gross, acc.pre);
        if (budget == 0) revert IFloorAmm.NothingToDo();
        uint256 before = b.sqrtP;
        w = _buyWalk(b, gross, budget, acc);
        if (w.tokens == 0) {
            if (tokensHeld(b) == 0) revert IFloorAmm.MathFailed(ERR_BOOK_EMPTY);
            revert IFloorAmm.NothingToDo();
        }
        if (w.tokens < minTokens) revert IFloorAmm.SlippageExceeded();
        (uint256[5] memory fees, uint256 total) = Fees.accLegs(acc);
        uint256 paid = w.money + total;
        if (paid > gross) revert IFloorAmm.Overflow();
        b.floor = _money(b.floor + fees[0]);
        r.gross = gross;
        r.net = w.money;
        r.refund = gross - paid;
        r.tokens = w.tokens;
        r.fees = fees;
        r.fromResale = w.fromResale;
        r.fromFirst = w.fromFirst;
        r.steps = w.steps;
        r.budgetHit = w.budgetHit;
        r.graduatedNow = w.graduatedNow;
        r.bondingMoney = w.bondingMoney;
        r.sqrtBefore = before;
        r.sqrtAfter = b.sqrtP;
    }



    function sellWalk(Book memory b, uint256 tokens, uint256 minOut) internal pure returns (BookSell memory r) {
        if (tokens == 0) revert IFloorAmm.NothingToDo();
        uint256 before = b.sqrtP;

        Fees.Acc memory acc = _feeAcc(b);
        WalkDown memory w = walkDown(b, tokens, acc);
        (uint256[5] memory fees, uint256 total) = Fees.accLegs(acc);
        if (w.tokens == 0 || w.money <= total) {
            if (w.money == 0 && moneyHeld(b) == 0) revert IFloorAmm.MathFailed(ERR_BOOK_EMPTY);
            revert IFloorAmm.NothingToDo();
        }
        uint256 out = w.money - total;
        if (out < minOut) revert IFloorAmm.SlippageExceeded();
        b.floor = _money(b.floor + fees[0]);
        r.tokensIn = tokens;
        r.unfilled = tokens - w.tokens;
        r.gross = w.money;
        r.fees = fees;
        r.out = out;
        r.steps = w.steps;
        r.sqrtBefore = before;
        r.sqrtAfter = b.sqrtP;
        r.fromF = w.fromF;
        r.fromK = w.fromK;
        r.fromC = w.fromC;
        r.fromPlace = w.fromPlace;
    }
}
