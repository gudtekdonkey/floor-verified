// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;




library FloorAmmOfficeStorage {

    bytes32 internal constant LAYOUT_SLOT = 0x60eea068bf4f689f1e6cf115121fb3b8704c9b99a077425e466b77413308ff00;

    struct Member {
        address wallet;
        uint16 shareBps;
        uint128 units;
    }


    struct Position {
        uint256 launchId;
        address buyer;
        uint128 cost;
        uint256 tokens;
    }

    struct Office {
        address controller;
        bool opened;
        bool mergeable;
        bool merged;
        uint16 cap;
        uint8 nPositions;
        uint16 shareSum;
        address pendingController;
        address quote;
        uint128 cash;
        uint128 unitsTotal;
        bytes32 mergeWith;
        address mergeController;
        bytes32 mergedFrom;
        Member[] members;
        mapping(address => uint256) slot;
        Position[6] positions;





        bytes32 merging;
        uint8 mergeRole;
        bool mergeInto;
        uint16 mergeLeft;
        uint128 mergeUnitsFrom;
        uint128 mergeValueFrom;
        uint128 mergeUnitsTo;
        uint128 mergeValueTo;
        uint128 mergeUnitsMoved;
    }

    struct Layout {
        mapping(bytes32 => Office) offices;
        mapping(bytes32 => bool) used;
    }

    function layout() internal pure returns (Layout storage l) {
        assembly ("memory-safe") {
            l.slot := LAYOUT_SLOT
        }
    }
}
