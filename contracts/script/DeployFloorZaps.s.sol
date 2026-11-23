// SPDX-License-Identifier: MIT
pragma solidity ^0.8.26;

import {Script, console2} from "forge-std/Script.sol";

import {IFloorAmm} from "../src/interfaces/IFloorAmm.sol";
import {FloorZapDeployer} from "../src/zap/FloorZapDeployer.sol";
import {FloorZapConfig} from "./FloorZapConfig.sol";
import {FLOOR_ZAP_DEPLOYER_SALT} from "./DeploySalts.sol";











contract DeployFloorZaps is Script {
    address internal constant FACTORY = 0x4e59b44847b379578588920cA78FbF26c0B4956C;
    bytes32 internal constant SALT_ZAP_DEPLOYER = FLOOR_ZAP_DEPLOYER_SALT;

    function run() external returns (FloorZapDeployer d, address[] memory zaps) {
        address deployer = vm.envAddress("DEPLOYER");
        address floorAmm = vm.envAddress("FLOOR_AMM");
        vm.startBroadcast(deployer);
        (d, zaps) = deploy(floorAmm, deployer);
        vm.stopBroadcast();
        console2.log("FloorZapDeployer", address(d));
        for (uint256 i; i < zaps.length; ++i) {
            console2.log("zap", zaps[i]);
        }
    }


    function deploy(address floorAmm, address authority) public returns (FloorZapDeployer d, address[] memory zaps) {
        d = FloorZapDeployer(zapDeployerAddress(floorAmm, authority));
        if (address(d).code.length == 0) {
            (bool ok,) = FACTORY.call(abi.encodePacked(SALT_ZAP_DEPLOYER, _initCode(floorAmm, authority)));
            require(ok && address(d).code.length != 0, "FloorZapDeployer");
        }
        FloorZapConfig.Instance[] memory xs = FloorZapConfig.forChain(block.chainid);
        zaps = new address[](xs.length);
        for (uint256 i; i < xs.length; ++i) {
            require(xs[i].router.code.length != 0, "router has no code");
            address z = d.zapOfRouter(xs[i].router);
            zaps[i] = z != address(0) ? z : d.deploy(xs[i].slot, xs[i].router, xs[i].family);
        }
    }

    function zapDeployerAddress(address floorAmm, address authority) public pure returns (address) {
        bytes32 h = keccak256(
            abi.encodePacked(bytes1(0xff), FACTORY, SALT_ZAP_DEPLOYER, keccak256(_initCode(floorAmm, authority)))
        );
        return address(uint160(uint256(h)));
    }

    function _initCode(address floorAmm, address authority) internal pure returns (bytes memory) {
        return abi.encodePacked(type(FloorZapDeployer).creationCode, abi.encode(IFloorAmm(floorAmm), authority));
    }
}
