// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;


library FloorSupplyV2 {

    function circulating(uint256 minted, uint256 burned, uint256 forSale, uint256 boughtBack, uint256 dead)
        internal
        pure
        returns (bool ok, uint256 s)
    {
        uint256 out = burned + forSale + boughtBack + dead;
        if (out > minted) return (false, 0);
        return (true, minted - out);
    }


    function sBelow(uint256 s, uint256 xc, uint256 xk) internal pure returns (uint256) {
        s = s > xc ? s - xc : 0;
        s = s > xk ? s - xk : 0;
        return s == 0 ? 1 : s;
    }
}
