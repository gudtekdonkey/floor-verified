// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;



library FloorDealFeeV2 {
    uint256 internal constant BPS = 10_000;

    uint16 internal constant CAP_DEFAULT_BPS = 1_000;

    uint16 internal constant CAP_MAX_BPS = 5_000;


    function dealFee(uint256 owed, uint256 bps) internal pure returns (bool ok, uint256 fee, uint256 rest) {
        if (bps > CAP_MAX_BPS) return (false, 0, 0);
        fee = _part(owed, bps);
        return (true, fee, owed - fee);
    }


    function dealFeeDebit(uint256 spent, uint256 bps) internal pure returns (bool ok, uint256 x) {
        if (bps > CAP_MAX_BPS) return (false, 0);
        if (bps == 0) return (true, spent);
        uint256 target = spent + 1;
        x = (target * BPS) / (BPS - bps);
        while (x > 0 && (x - 1) - _part(x - 1, bps) >= target) --x;
        while (x - _part(x, bps) < target) ++x;
        return (true, x - 1);
    }

    function _part(uint256 v, uint256 bps) private pure returns (uint256) {
        return bps == 0 || v == 0 ? 0 : (v * bps) / BPS;
    }
}
