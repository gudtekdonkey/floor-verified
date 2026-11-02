// SPDX-License-Identifier: MIT
pragma solidity ^0.8.26;

import {Script, console2} from "forge-std/Script.sol";

import {IFloorAmm} from "../src/interfaces/IFloorAmm.sol";
import {FloorRouterDeployer} from "../src/zap/FloorRouterDeployer.sol";
import {FloorZapConfig} from "./FloorZapConfig.sol";
import {FLOOR_ROUTER_DEPLOYER_SALT} from "./DeploySalts.sol";












contract DeployFloorRouters is Script {
    address internal constant FACTORY = 0x4e59b44847b379578588920cA78FbF26c0B4956C;
    bytes32 internal constant SALT_ROUTER_DEPLOYER = FLOOR_ROUTER_DEPLOYER_SALT;

    function run() external returns (FloorRouterDeployer d, address[] memory instances) {
        require(
            block.chainid == 31337 || vm.envOr("FLOOR_OWNER_DEPLOY", false),
            "DeployFloorRouters: a dry run only (anvil); FLOOR_OWNER_DEPLOY=1 is the owner's runbook"
        );
        address deployer = vm.envAddress("DEPLOYER");
        address floorAmm = vm.envAddress("FLOOR_AMM");
        vm.startBroadcast(deployer);
        (d, instances) = deploy(floorAmm, deployer);
        vm.stopBroadcast();
        console2.log("FloorRouterDeployer", address(d));
        for (uint256 i; i < instances.length; ++i) {
            console2.log("router", instances[i]);
        }
    }


    function deploy(address floorAmm, address authority)
        public
        returns (FloorRouterDeployer d, address[] memory instances)
    {
        d = FloorRouterDeployer(routerDeployerAddress(floorAmm, authority));
        if (address(d).code.length == 0) {
            (bool ok,) = FACTORY.call(abi.encodePacked(SALT_ROUTER_DEPLOYER, _initCode(floorAmm, authority)));
            require(ok && address(d).code.length != 0, "FloorRouterDeployer");
        }
        FloorZapConfig.Instance[] memory xs = FloorZapConfig.forChain(block.chainid);
        instances = new address[](xs.length);
        for (uint256 i; i < xs.length; ++i) {
            require(xs[i].router.code.length != 0, "router has no code");
            address x = d.instanceOfRouter(xs[i].router);
            instances[i] = x != address(0) ? x : d.deploy(xs[i].slot, xs[i].router, xs[i].family);
        }
    }

    function routerDeployerAddress(address floorAmm, address authority) public pure returns (address) {
        bytes32 h = keccak256(
            abi.encodePacked(bytes1(0xff), FACTORY, SALT_ROUTER_DEPLOYER, keccak256(_initCode(floorAmm, authority)))
        );
        return address(uint160(uint256(h)));
    }

    function _initCode(address floorAmm, address authority) internal pure returns (bytes memory) {
        return abi.encodePacked(type(FloorRouterDeployer).creationCode, abi.encode(IFloorAmm(floorAmm), authority));
    }
}
