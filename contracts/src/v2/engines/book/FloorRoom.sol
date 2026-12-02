// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IFloorAmm} from "../../../interfaces/IFloorAmm.sol";
import {FloorSqrtV2 as Q} from "../../math/FloorSqrtV2.sol";
import {FloorBookWalk as W} from "./FloorBookWalk.sol";
import {FloorSplitRelay as SR} from "./FloorSplitRelay.sol";




library FloorRoom {
    uint256 private constant U128 = type(uint128).max;
    uint256 private constant U64 = type(uint64).max;



    struct List {
        uint256[] lo;
        uint256[] hi;
        uint256[] tok;
        uint256[] claim;
        uint256 n;
        uint256 mask;
        uint256 cp;
        uint256 kp;
    }



    struct Pair {
        uint256 u;
        uint256 d;
        uint256 tier;
        uint256 b;
        uint256 c;
    }

    function _kept(List memory r, uint256 i) private pure returns (bool) {
        return r.tok[i] != 0 || r.claim[i] != 0;
    }




    function makeRoom(List memory r, uint256 target) internal pure returns (uint256 merges, uint256 tiers) {
        uint256 i;
        while (i < r.n && r.n > target) {
            if (!_kept(r, i) && r.lo[i] == r.hi[i]) _drop(r, i, 1);
            else ++i;
        }
        while (r.n > target) {
            Pair memory best;
            bool has;
            bool hasUp;
            uint256 up;
            for (uint256 j; j < r.n; ++j) {
                if (!_kept(r, j)) continue;
                if (hasUp && j - up <= 2) {
                    Pair memory c = Pair(up, j, (r.mask >> up) & 1 == (r.mask >> j) & 1 ? 0 : 1, r.hi[up], r.lo[j]);
                    if (!has || _beats(c, best)) {
                        if (!_vs(r.lo[up], r.hi[up], r.lo[j], r.hi[j], r.tok[up], r.tok[j])) c.tier += 2;
                        if (!has || _beats(c, best)) (best, has) = (c, true);
                    }
                }
                (up, hasUp) = (j, true);
            }

            if (!has) break;
            _merge(r, best.u, best.d);
            ++merges;
            tiers |= 1 << best.tier;
        }
    }

    function _beats(Pair memory c, Pair memory o) private pure returns (bool) {
        if (c.tier != o.tier) return c.tier < o.tier;
        uint256 w = c.b * o.c;
        uint256 wo = o.b * c.c;
        if (w != wo) return w < wo;
        return c.d > o.d;
    }



    function _vs(uint256 a, uint256 b, uint256 c, uint256 dh, uint256 tu, uint256 td) private pure returns (bool) {
        uint256 t = tu + td;
        t = (t == 0 ? 0 : t - 1) << 32;
        uint256 tdw = td << 32;
        uint256 rd1 = tdw * (b - c) / b;
        uint256 lu1 = _divUp(t * (dh - c), dh);
        uint256 lu2 = _divUp(((tu == 0 ? 0 : tu - 1) << 32) * (a - c), c);
        uint256 rd2 = tdw * (b - dh) / b;
        return lu1 <= U128 && rd1 <= U128 && lu1 <= rd1 && lu2 <= U128 && rd2 <= U128 && lu2 <= rd2;
    }

    function _divUp(uint256 x, uint256 d) private pure returns (uint256) {
        return x / d + (x % d == 0 ? 0 : 1);
    }


    function _settle(uint256 t, uint256 claim, uint256 lo, uint256 hi) private pure returns (uint256) {
        (bool ok, uint256 l) = Q.liquidityForTokens(lo, hi, t);
        if (!ok) revert IFloorAmm.Overflow();
        uint256 m;
        (ok, m) = Q.moneyBetween(l, lo, hi, true);
        if (!ok) revert IFloorAmm.Overflow();
        return m > claim ? m - claim : 0;
    }




    function _merge(List memory r, uint256 u, uint256 d) private pure {
        uint256 bu = (r.mask >> u) & 1;
        uint256 bd = (r.mask >> d) & 1;
        uint256 owner = bu == bd || r.tok[u] > r.tok[d] ? bu : r.tok[d] > r.tok[u] ? bd : 0;
        if (bu != bd) {
            uint256 x = owner == bu ? d : u;
            uint256 v = _settle(r.tok[x], r.claim[x], r.lo[x], r.hi[x]);
            if (owner == 1) {
                if (v > r.kp) v = r.kp;
                r.kp -= v;
                r.cp += v;
                if (r.cp > U128) revert IFloorAmm.Overflow();
            } else {
                if (v > r.cp) v = r.cp;
                r.cp -= v;
                r.kp += v;
                if (r.kp > U128) revert IFloorAmm.Overflow();
            }
        }
        r.lo[u] = r.lo[d];
        r.tok[u] += r.tok[d];
        r.claim[u] += r.claim[d];
        if (r.tok[u] > U64 || r.claim[u] > U128) revert IFloorAmm.Overflow();
        r.mask = (r.mask & ~(uint256(1) << u)) | (owner << u);
        _drop(r, u + 1, d - u);
    }


    function _drop(List memory r, uint256 at, uint256 w) private pure {
        uint256 n = r.n;
        for (uint256 k = at; k < n - w; ++k) {
            r.lo[k] = r.lo[k + w];
            r.hi[k] = r.hi[k + w];
            r.tok[k] = r.tok[k + w];
            r.claim[k] = r.claim[k + w];
        }
        for (uint256 k = n - w; k < n; ++k) {
            r.lo[k] = 0;
            r.hi[k] = 0;
            r.tok[k] = 0;
            r.claim[k] = 0;
        }
        r.mask = (r.mask & ((uint256(1) << at) - 1)) | ((r.mask >> (at + w)) << at);
        r.n = n - w;
    }










    function serve() internal view {
        if (_cd(4) == 1) _serveTailSafe();
        if (_cd(4) == 4) _serveTail();
        if (_cd(4) == 2) _serveK();
        if (_cd(4) == 3) _serveAfter();
        uint256 n = _cd(0x24);
        uint256 target = _cd(0x44);
        if (n > 32) revert IFloorAmm.Overflow();
        List memory r;
        r.n = n;
        r.mask = _cd(0x64);
        r.cp = _cd(0x84);
        r.kp = _cd(0xa4);
        r.lo = _list(0x124, n);
        r.hi = _list(0x124 + n * 0x20, n);
        r.tok = _list(0x124 + n * 0x40, n);
        r.claim = _list(0x124 + n * 0x60, n);
        uint256 merges;
        if (SR._worthLaying(_cd(0xc4), _cd(0xe4), W._money(r.cp + r.kp), _cd(0x104))) {
            (uint256 mg, uint256 tiers) = makeRoom(r, target);
            merges = mg | tiers << 8;
        }
        uint256 m = r.n;
        uint256 w = n * 0x20;
        uint256[] memory lo = r.lo;
        uint256[] memory hi = r.hi;
        uint256[] memory tok = r.tok;
        uint256[] memory claim = r.claim;
        uint256 mask = r.mask;
        uint256 cp = r.cp;
        uint256 kp = r.kp;
        assembly ("memory-safe") {
            let o := mload(0x40)
            mstore(o, m)
            mstore(add(o, 0x20), mask)
            mstore(add(o, 0x40), cp)
            mstore(add(o, 0x60), kp)
            mstore(add(o, 0x80), merges)
            mcopy(add(o, 0xa0), add(lo, 0x20), w)
            mcopy(add(add(o, 0xa0), w), add(hi, 0x20), w)
            mcopy(add(add(o, 0xa0), mul(w, 2)), add(tok, 0x20), w)
            mcopy(add(add(o, 0xa0), mul(w, 3)), add(claim, 0x20), w)
            return(o, add(0xa0, mul(w, 4)))
        }
    }



    function _serveTailSafe() private view {
        bytes4 ovf = IFloorAmm.Overflow.selector;
        assembly ("memory-safe") {
            let o := mload(0x40)
            calldatacopy(o, 0, calldatasize())
            mstore(add(o, 0x04), 4)
            let ok := staticcall(gas(), address(), o, calldatasize(), 0, 0)
            returndatacopy(o, 0, returndatasize())
            if ok { return(o, returndatasize()) }
            if iszero(and(eq(returndatasize(), 4), eq(and(mload(o), shl(224, 0xffffffff)), ovf))) {
                revert(o, returndatasize())
            }
            calldatacopy(o, calldatasize(), 0xc0)
            return(o, 0xc0)
        }
    }


    function _serveTail() private view {
        (bool ok, SR.Seg memory g, uint256 t) = SR._cTail(_cd(0x24), _cd(0x44), _cd(0x64), _cd(0x84), _cd(0xa4));
        uint256 lo = g.lo;
        uint256 hi = g.hi;
        uint256 m = g.money;
        uint256 fi = g.fIn;
        assembly ("memory-safe") {
            let o := mload(0x40)
            mstore(o, ok)
            mstore(add(o, 0x20), lo)
            mstore(add(o, 0x40), hi)
            mstore(add(o, 0x60), m)
            mstore(add(o, 0x80), fi)
            mstore(add(o, 0xa0), t)
            return(o, 0xc0)
        }
    }

    function _serveK() private view {
        SR.Seg memory g = SR._kPieceCut(_cd(0x24), _cd(0x44), _cd(0x64), _cd(0x84));
        assembly ("memory-safe") {
            return(g, 0x80)
        }
    }

    function _serveAfter() private pure {
        (bool ok, uint256 x) = Q.sqrtAfterTokens(_cd(0x24), _cd(0x44), _cd(0x64));
        assembly ("memory-safe") {
            mstore(0, ok)
            mstore(0x20, x)
            return(0, 0x40)
        }
    }

    function _cd(uint256 o) private pure returns (uint256 v) {
        assembly ("memory-safe") {
            v := calldataload(o)
        }
    }

    function _list(uint256 o, uint256 n) private pure returns (uint256[] memory a) {
        a = new uint256[](n);
        assembly ("memory-safe") {
            calldatacopy(add(a, 0x20), o, mul(n, 0x20))
        }
    }
}



abstract contract FloorRoomHost {

    function roomOf() external view {
        FloorRoom.serve();
    }
}
