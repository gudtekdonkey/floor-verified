// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.26;

import {IFloorAmm} from "../src/interfaces/IFloorAmm.sol";
import {FloorRouterDeployer} from "../src/zap/FloorRouterDeployer.sol";
import {FLOOR_ROUTER_DEPLOYER_SALT} from "./DeploySalts.sol";







address constant ROUTER_DEPLOYER_FACTORY = 0x4e59b44847b379578588920cA78FbF26c0B4956C;

function floorRouterDeployerInitCode(address floorAmm, address authority) pure returns (bytes memory) {
    return abi.encodePacked(type(FloorRouterDeployer).creationCode, abi.encode(IFloorAmm(floorAmm), authority));
}

function floorRouterDeployerAddress(address floorAmm, address authority) pure returns (address) {
    bytes32 h = keccak256(
        abi.encodePacked(
            bytes1(0xff),
            ROUTER_DEPLOYER_FACTORY,
            FLOOR_ROUTER_DEPLOYER_SALT,
            keccak256(floorRouterDeployerInitCode(floorAmm, authority))
        )
    );
    return address(uint160(uint256(h)));
}
