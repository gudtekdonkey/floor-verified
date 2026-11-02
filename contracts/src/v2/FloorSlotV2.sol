// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {FloorRewards as Rw} from "../libraries/FloorRewards.sol";
import {FloorBookStorage as S} from "./storage/FloorBookStorage.sol";


library FloorSlotV2 {
    function member(S.RewardsV2 storage R, uint256 i) internal view returns (address m) {
        m = R.slotMember[i];
        if (m == address(0)) {
            bytes32 h = R.slotHandle[i];
            if (h != bytes32(0)) m = Rw.store().handleWallet[h];
        }
    }
}
