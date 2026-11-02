// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;




library FloorMilestonesV2 {
    error RowInvalid();


    function bookedFromRemainder(uint256 r, uint16 thetaBps) internal pure returns (uint256) {
        if (thetaBps > 10_000) revert RowInvalid();
        return r * (10_000 - thetaBps) / 10_000;
    }


    function splitByRow(uint256 amount, uint16 platformBps, uint16 floorBps)
        internal
        pure
        returns (uint256 platform, uint256 floorToken, uint256 class_)
    {
        if (uint256(platformBps) + floorBps > 10_000) revert RowInvalid();
        platform = amount * platformBps / 10_000;
        floorToken = amount * floorBps / 10_000;
        class_ = amount - platform - floorToken;
    }



    function teamSplit(uint256 amount, bool[3] memory present) internal pure returns (uint256[3] memory ref, uint256 slot) {
        uint256 tenth = amount / 10;
        uint8[3] memory w = [90, 9, 1];
        uint256 paid;
        for (uint256 i; i < 3; ++i) {
            if (present[i]) {
                ref[i] = tenth * w[i] / 100;
                paid += ref[i];
            }
        }
        slot = amount - paid;
    }


    function slotSplit(uint256 slot, uint16[] memory sharesBps) internal pure returns (uint256[] memory parts, uint256 dust) {
        parts = new uint256[](sharesBps.length);
        uint256 paid;
        for (uint256 i; i < sharesBps.length; ++i) {
            parts[i] = slot * sharesBps[i] / 10_000;
            paid += parts[i];
        }
        dust = slot - paid;
    }
}
