// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IFloorAmm} from "../../interfaces/IFloorAmm.sol";
import {FloorRewards as Rw} from "../../libraries/FloorRewards.sol";
import {FloorBookStorage as S} from "../storage/FloorBookStorage.sol";
import {IFloorBookEvents} from "../FloorBookTypes.sol";


interface IFloorTokenV2 {
    function addReward(uint256 amount) external;
    function bookState()
        external
        view
        returns (uint128 index, uint64 wMatured, uint64 wPending, uint128 carry, uint128 dust);
    function positionOf(address a)
        external
        view
        returns (uint64 amount, uint64 avgTs, uint128 owed, bool matured, uint128 indexSnap);
    function takeOwed(address wallet) external returns (uint256);
}



library FloorCreditV2 {



    function team(S.LaunchV2 storage L, S.RewardsV2 storage R, uint256 amount) internal returns (uint256 toRefs) {
        if (amount == 0) return 0;
        address[3] memory cr = R.creatorRef;
        uint256[3] memory refs;
        uint256 rest = amount;
        if (cr[0] != address(0) || cr[1] != address(0) || cr[2] != address(0)) {
            (uint256[3] memory bps, uint256 og) = Rw.creatorBps(Rw.store(), cr, L.createdAt);
            (refs, rest) = Rw.slices(amount, [cr[0] != address(0), cr[1] != address(0), cr[2] != address(0)], bps);
            for (uint256 i; i < 3; ++i) {
                if (refs[i] != 0) R.creatorRefOwed[i] = add(R.creatorRefOwed[i], refs[i]);
                toRefs += refs[i];
            }
            noteRefs(3, refs, og);
        }
        uint32[10] memory w = R.slotWeightPpb;
        bool any;
        for (uint256 i; i < Rw.MAX_MEMBERS; ++i) {
            if (w[i] != 0) any = true;
        }
        if (!any) {
            R.creatorOwed = add(R.creatorOwed, rest);
            return toRefs;
        }
        (uint256[10] memory parts, uint256 dust) = Rw.splitMembers(rest, w);
        uint256 total;
        for (uint256 i; i < Rw.MAX_MEMBERS; ++i) {
            if (parts[i] != 0) R.slotOwed[i] = add(R.slotOwed[i], parts[i]);
            total += parts[i];
        }
        R.slotOwedTotal = add(R.slotOwedTotal, total);
        if (dust != 0) L.f = add(L.f, dust);
    }




    bytes32 private constant REF_SLICES = keccak256("floor.book.v2.refSlices");


    function noteRefWallet(address wallet) internal {
        bytes32 k = REF_SLICES;
        assembly ("memory-safe") {
            tstore(add(k, 7), wallet)
        }
    }


    function noteRefs(uint256 base, uint256[3] memory parts, uint256 og) internal {
        bytes32 k = REF_SLICES;
        for (uint256 i; i < 3; ++i) {
            uint256 v = parts[i];
            if (v == 0) continue;
            assembly ("memory-safe") {
                let at := add(k, add(base, i))
                tstore(at, add(tload(at), v))
            }
        }
        if (og != 0) {
            assembly ("memory-safe") {
                tstore(add(k, 6), or(tload(add(k, 6)), og))
            }
        }
    }





    function emitRefs(uint256 id, address trader) internal {
        bytes32 k = REF_SLICES;
        uint256[3] memory t;
        uint256[3] memory c;
        uint256 og;
        address w;
        bool any;
        for (uint256 i; i < 3; ++i) {
            uint256 a;
            uint256 b;
            assembly ("memory-safe") {
                a := tload(add(k, i))
                b := tload(add(k, add(3, i)))
            }
            (t[i], c[i]) = (a, b);
            if (a != 0 || b != 0) any = true;
        }
        if (!any) {

            assembly ("memory-safe") {
                tstore(add(k, 6), 0)
            }
            return;
        }
        assembly ("memory-safe") {
            og := tload(add(k, 6))
            w := tload(add(k, 7))
            for { let i := 0 } lt(i, 8) { i := add(i, 1) } { tstore(add(k, i), 0) }
        }
        emit IFloorBookEvents.RefSlices(id, trader, t, c, uint8(og), w);
    }



    bytes32 private constant HOLDER_DEFER = keccak256("floor.book.v2.holder.defer");



    function holder(uint256 id, S.LaunchV2 storage L, S.RewardsV2 storage R, uint256 amount) internal {
        if (amount == 0) return;
        R.holderOwed = add(R.holderOwed, amount);
        bytes32 k = HOLDER_DEFER;
        bool deferred;
        assembly ("memory-safe") {
            deferred := tload(k)
            if deferred { tstore(add(k, 1), add(tload(add(k, 1)), amount)) }
        }
        if (!deferred) _addReward(id, L.token, amount);
    }



    function _addReward(uint256 id, address token, uint256 amount) private {
        IFloorTokenV2(token).addReward(amount);
        (uint128 index, uint64 w,, uint128 carry,) = IFloorTokenV2(token).bookState();
        emit IFloorBookEvents.HolderIndexRolled(id, index, w, 0, carry);
    }





    function holderFee(uint256 id, S.LaunchV2 storage L, S.RewardsV2 storage R, uint256 amount) internal {
        if (amount == 0) return;
        bytes32 k = SELL_DEFER;
        bool deferred;
        assembly ("memory-safe") {
            deferred := tload(k)
            if deferred { tstore(add(k, 1), add(tload(add(k, 1)), amount)) }
        }
        if (deferred) return;
        _holderFeeNow(id, L, R, amount);
    }


    function _holderFeeNow(uint256 id, S.LaunchV2 storage L, S.RewardsV2 storage R, uint256 amount) private returns (uint256) {
        (, uint64 w,,,) = IFloorTokenV2(L.token).bookState();
        if (w == 0) {
            L.f = add(L.f, amount);
            return amount;
        }
        holder(id, L, R, amount);
        return 0;
    }



    bytes32 private constant SELL_DEFER = keccak256("floor.book.v2.holder.sell-defer");

    function deferSellFee() internal {
        bytes32 k = SELL_DEFER;
        assembly ("memory-safe") {
            tstore(k, 1)
        }
    }



    function flushSellFee(uint256 id, S.LaunchV2 storage L, S.RewardsV2 storage R) internal returns (uint256 toF) {
        bytes32 k = SELL_DEFER;
        uint256 amount;
        assembly ("memory-safe") {
            amount := tload(add(k, 1))
            tstore(k, 0)
            tstore(add(k, 1), 0)
        }
        if (amount != 0) toF = _holderFeeNow(id, L, R, amount);
    }





    function deferHolder() internal {
        bytes32 k = HOLDER_DEFER;
        assembly ("memory-safe") {
            tstore(k, 1)
        }
    }

    function flushHolder(uint256 id, address token) internal {
        bytes32 k = HOLDER_DEFER;
        uint256 amount;
        assembly ("memory-safe") {
            amount := tload(add(k, 1))
            tstore(k, 0)
            tstore(add(k, 1), 0)
        }
        if (amount != 0) _addReward(id, token, amount);
    }


    function heldIn(address x) internal view returns (uint256) {
        Rw.Store storage r = Rw.store();
        return S.layout().held[x] + r.owedTotal[x] + r.bucket[x] + r.holderBucket[x];
    }

    function add(uint128 a, uint256 b) internal pure returns (uint128) {
        uint256 v = uint256(a) + b;
        if (v > type(uint128).max) revert IFloorAmm.Overflow();
        return uint128(v);
    }
}
