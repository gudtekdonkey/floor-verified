// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;





library FloorQuoteAlias {

    address internal constant ARC_USDC_VIEW = 0x3600000000000000000000000000000000000000;

    address internal constant OP_LEGACY_ETH = 0xDeadDeAddeAddEAddeadDEaDDEAdDeaDDeAD0000;

    function refused(address q) internal pure returns (bool) {
        return q == ARC_USDC_VIEW || q == OP_LEGACY_ETH;
    }
}
