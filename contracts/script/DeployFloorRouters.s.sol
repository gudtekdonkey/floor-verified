// SPDX-License-Identifier: MIT
pragma solidity ^0.8.26;

import {Script, console2} from "forge-std/Script.sol";

import {IFloorAmm} from "../src/interfaces/IFloorAmm.sol";
import {FloorRouterDeployer} from "../src/zap/FloorRouterDeployer.sol";
import {FloorZapConfig} from "./FloorZapConfig.sol";
import {FLOOR_ROUTER_DEPLOYER_SALT} from "./DeploySalts.sol";
import {ZapFamily} from "../src/zap/ZapFamily.sol";













library FloorRouterTestnetRows {
    uint256 internal constant SEPOLIA = 11155111;
    uint256 internal constant HYPEREVM_TESTNET = 998;

    bytes32 internal constant UNISWAP_UR = "uniswap-ur";
    bytes32 internal constant HYPERSWAP = "hyperswap";

    uint256 internal constant COUNT = 2;

    function all() internal pure returns (FloorZapConfig.Instance[] memory xs) {
        xs = new FloorZapConfig.Instance[](COUNT);
        xs[0] = FloorZapConfig.Instance(SEPOLIA, UNISWAP_UR, 0x7DfD4F31be6814D2906BDE155c3e1B146EAc1468, ZapFamily.UNIVERSAL);
        xs[1] = FloorZapConfig.Instance(HYPEREVM_TESTNET, HYPERSWAP, 0x51c5958FFb3e326F8d7AA945948159f1FF27e14A, ZapFamily.V3);
    }

    function forChain(uint256 chainId) internal pure returns (FloorZapConfig.Instance[] memory out) {
        FloorZapConfig.Instance[] memory xs = all();
        uint256 n;
        for (uint256 i; i < xs.length; ++i) {
            if (xs[i].chainId == chainId) ++n;
        }
        out = new FloorZapConfig.Instance[](n);
        n = 0;
        for (uint256 i; i < xs.length; ++i) {
            if (xs[i].chainId == chainId) out[n++] = xs[i];
        }
    }
}















contract DeployFloorRouters is Script {
    address internal constant FACTORY = 0x4e59b44847b379578588920cA78FbF26c0B4956C;
    bytes32 internal constant SALT_ROUTER_DEPLOYER = FLOOR_ROUTER_DEPLOYER_SALT;


    address public constant CANONICAL = 0x3e70158e54E91d2984c0F3B66ce2cE730d1E0e11;

    function run() external returns (FloorRouterDeployer d, address[] memory instances) {
        require(
            block.chainid == 31337 || vm.envOr("FLOOR_OWNER_DEPLOY", false),
            "DeployFloorRouters: a dry run only (anvil); FLOOR_OWNER_DEPLOY=1 is the deploy runbook"
        );
        address deployer = vm.envAddress("DEPLOYER");
        address floorAmm = vm.envAddress("FLOOR_AMM");
        check(floorAmm, deployer, block.chainid != 31337);
        vm.startBroadcast(deployer);
        (d, instances) = deploy(floorAmm, deployer);
        vm.stopBroadcast();
        console2.log("FloorRouterDeployer", address(d));
        for (uint256 i; i < instances.length; ++i) {
            console2.log("router", instances[i]);
        }
    }



    function check(address floorAmm, address authority, bool pinned) public view {
        require(floorAmm.code.length != 0, "DeployFloorRouters: FloorAmm has no code");
        require(!pinned || rowsFor(block.chainid).length != 0, "DeployFloorRouters: no rows on this chain");
        address d = routerDeployerAddress(floorAmm, authority);
        if (d == CANONICAL) return;
        require(!pinned, "DeployFloorRouters: not the canonical FloorRouterDeployer (key, FloorAmm or build)");
        console2.log("DeployFloorRouters: dry run, non-canonical deployer", d);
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
        FloorZapConfig.Instance[] memory xs = rowsFor(block.chainid);
        instances = new address[](xs.length);
        for (uint256 i; i < xs.length; ++i) {
            require(xs[i].router.code.length != 0, "router has no code");
            address x = d.instanceOfRouter(xs[i].router);
            instances[i] = x != address(0) ? x : d.deploy(xs[i].slot, xs[i].router, xs[i].family);
        }
    }



    function rowsFor(uint256 chainId) public pure returns (FloorZapConfig.Instance[] memory xs) {
        xs = FloorZapConfig.forChain(chainId);
        if (xs.length == 0) xs = FloorRouterTestnetRows.forChain(chainId);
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
