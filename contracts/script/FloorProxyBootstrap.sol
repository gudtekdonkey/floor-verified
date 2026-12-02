// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.28;

import {UUPSUpgradeable} from "@openzeppelin/contracts/proxy/utils/UUPSUpgradeable.sol";









contract FloorProxyBootstrap is UUPSUpgradeable {

    address public immutable DEPLOYER;

    error NotDeployer();

    constructor(address deployer_) {
        DEPLOYER = deployer_;
    }

    function _authorizeUpgrade(address) internal view override {
        if (msg.sender != DEPLOYER) revert NotDeployer();
    }
}
