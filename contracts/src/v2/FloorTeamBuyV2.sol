// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {IFloorAmm} from "../interfaces/IFloorAmm.sol";
import {FloorStorage} from "../FloorStorage.sol";
import {FloorRewards as Rw} from "../libraries/FloorRewards.sol";
import {FloorBookStorage as S} from "./storage/FloorBookStorage.sol";
import {FloorCreditV2 as Cr} from "./engines/FloorCreditV2.sol";
import {FloorSlotV2 as Sl} from "./FloorSlotV2.sol";



abstract contract FloorTeamBuyV2 is FloorStorage {

    uint256 internal constant TOKEN_SCALE = 1e12;
    uint256 internal constant PLACES = 10;

    function _v2(uint256 id) internal view returns (S.LaunchV2 storage L) {
        L = S.layout().launches[id];
        if (L.token == address(0)) revert IFloorAmm.UnknownLaunch();
    }



    function _split(uint256 id, S.LaunchV2 storage L, S.RewardsV2 storage R, address wallet)
        internal
        returns (uint256[10] memory chain)
    {
        uint256 buy = R.teamBuyOwed;
        if (buy == 0 || block.timestamp < L.creatorUnlockAt) return chain;
        R.teamBuyOwed = 0;
        uint32[10] memory w = R.slotWeightPpb;
        uint256 sum;
        for (uint256 i; i < PLACES; ++i) {
            sum += w[i];
        }
        uint256[10] memory parts;
        if (sum == 0) {
            parts[0] = buy;
        } else {
            uint256 dust;
            (parts, dust) = Rw.splitMembers(buy, w);
            parts[0] += dust;
        }
        for (uint256 i; i < PLACES; ++i) {
            R.teamBuyPart[i] += uint64(parts[i]);
            chain[i] = parts[i] * TOKEN_SCALE;
        }
        uint256 paid0 = wallet != address(0) && _payee(L, R, 0) == wallet ? chain[0] : 0;
        emit IFloorAmm.CreatorBuyUnlocked(id, L.creator, buy * TOKEN_SCALE, chain, paid0);
    }


    function _payee(S.LaunchV2 storage L, S.RewardsV2 storage R, uint256 i) internal view returns (address) {
        return i == 0 ? L.creator : Sl.member(R, i);
    }


    function _covers(address x) internal view {
        uint256 bal = x == NATIVE_QUOTE ? address(this).balance : IERC20(x).balanceOf(address(this));
        if (bal < Cr.heldIn(x)) revert IFloorAmm.ClaimsShort();
    }
}
