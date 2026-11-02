// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.28;

import {TimelockController} from "@openzeppelin/contracts/governance/TimelockController.sol";
import {ERC1967Proxy} from "@openzeppelin/contracts/proxy/ERC1967/ERC1967Proxy.sol";
import {UUPSUpgradeable} from "@openzeppelin/contracts/proxy/utils/UUPSUpgradeable.sol";
import {IFloorAmm} from "../src/interfaces/IFloorAmm.sol";
import {FloorAmmV2} from "../src/v2/FloorAmmV2.sol";
import {FloorAmmCreateV2} from "../src/v2/FloorAmmCreateV2.sol";
import {FloorAmmRegistryV2} from "../src/v2/FloorAmmRegistryV2.sol";
import {FloorAmmClaimsV2} from "../src/v2/FloorAmmClaimsV2.sol";
import {FloorAmmViewsV2} from "../src/v2/FloorAmmViewsV2.sol";
import {FloorAmmGovV2} from "../src/v2/FloorAmmGovV2.sol";
import {FloorBookEngine} from "../src/v2/engines/FloorBookEngine.sol";
import {FloorBuyEngine} from "../src/v2/engines/FloorBuyEngine.sol";
import {FloorSellEngine} from "../src/v2/engines/FloorSellEngine.sol";
import {IFloorBookEngine} from "../src/v2/engines/IFloorBookEngine.sol";
import {FloorTokenIndexed} from "../src/v2/token/FloorTokenIndexed.sol";
import {FloorProxyBootstrap} from "./FloorProxyBootstrap.sol";

import {FLOOR_ZAP_DEPLOYER_SALT, FLOOR_ROUTER_DEPLOYER_SALT} from "./DeploySalts.sol";

















abstract contract DeployCore {

    bytes32 internal constant AMM_PROXY_SALT_MINED = 0x0000000000000000000000000000000000000000000000000000000000000000;

    address internal constant FLOOR_CREATE2_FACTORY = 0x4e59b44847b379578588920cA78FbF26c0B4956C;


    uint256 internal constant INITIAL_DELAY = 10 minutes;
    uint256 internal constant FINAL_DELAY = 1 weeks;

    uint256 internal constant GOVERNANCE_DELAY = 1 hours;







    bytes32 internal constant SALT_TIMELOCK = keccak256("floor-amm.v2.timelock");
    bytes32 internal constant SALT_GOV_TIMELOCK = keccak256("floor-amm.v2.governance-timelock");
    bytes32 internal constant SALT_TOKEN_IMPL = keccak256("floor-amm.v2.token-impl");
    bytes32 internal constant SALT_GOV = keccak256("floor-amm.v2.gov-module");
    bytes32 internal constant SALT_VIEWS = keccak256("floor-amm.v2.views-module");
    bytes32 internal constant SALT_CLAIMS = keccak256("floor-amm.v2.claims-module");
    bytes32 internal constant SALT_REGISTRY = keccak256("floor-amm.v2.registry-module");


    bytes32 internal constant SALT_BUY = keccak256("floor-amm.v2.buy-engine");
    bytes32 internal constant SALT_SELL = keccak256("floor-amm.v2.sell-engine");
    bytes32 internal constant SALT_BOOK = keccak256("floor-amm.v2.book-engine");
    bytes32 internal constant SALT_CREATE = keccak256("floor-amm.v2.create-module");
    bytes32 internal constant SALT_AMM_IMPL = keccak256("floor-amm.v2.amm-impl");

    bytes32 internal constant SALT_PROXY_BOOTSTRAP = keccak256("floor-amm.v2.proxy-bootstrap");




    bytes32 internal constant SALT_AMM_PROXY = 0x3fc3a42994954abe91124e20465f2e5c25c61d95dcc03ad303e04dbbcce35362;


    struct Salts {
        bytes32[12] core;
        bytes32 ammProxy;
    }

    struct Deployed {

        address timelock;

        address governanceTimelock;

        address tokenImpl;
        address gov;
        address views;
        address claims;
        address registry;

        address buyEngine;
        address sellEngine;
        address book;
        address create;
        address ammImpl;

        address bootstrap;

        address floorAmm;
    }

    error NoCreate2Factory();
    error Create2Failed();


    function _defaultSalts() internal pure returns (Salts memory s) {
        s.core = [
            SALT_TIMELOCK,
            SALT_GOV_TIMELOCK,
            SALT_TOKEN_IMPL,
            SALT_GOV,
            SALT_VIEWS,
            SALT_CLAIMS,
            SALT_REGISTRY,
            SALT_BUY,
            SALT_SELL,
            SALT_BOOK,
            SALT_CREATE,
            SALT_AMM_IMPL
        ];
        s.ammProxy = SALT_AMM_PROXY;
    }


    function _coreNames() internal pure returns (string[12] memory) {
        return [
            "timelock",
            "governance-timelock",
            "token-impl",
            "gov-module",
            "views-module",
            "claims-module",
            "registry-module",
            "buy-engine",
            "sell-engine",
            "book-engine",
            "create-module",
            "amm-impl"
        ];
    }



    function _unminedSalt() internal pure returns (string memory) {
        Salts memory s = _defaultSalts();
        if (s.ammProxy == keccak256("floor-amm.v2.amm-proxy")) return "amm-proxy";
        string[12] memory names = _coreNames();
        for (uint256 i; i < 12; ++i) {
            if (s.core[i] == keccak256(abi.encodePacked("floor-amm.v2.", names[i]))) return names[i];
        }
        return "";
    }


    function _deployCore(address deployer) internal returns (Deployed memory d) {
        return _deployCore(deployer, _defaultSalts());
    }




    function _deployCore(address deployer, Salts memory s) internal returns (Deployed memory d) {
        if (FLOOR_CREATE2_FACTORY.code.length == 0) revert NoCreate2Factory();
        address[12] memory a;
        for (uint256 i; i < 12; ++i) {
            a[i] = _create2Once(s.core[i], _coreInitCode(i, deployer, a));
        }
        (d.timelock, d.governanceTimelock, d.tokenImpl, d.gov, d.views, d.claims) = (a[0], a[1], a[2], a[3], a[4], a[5]);
        (d.registry, d.buyEngine, d.sellEngine, d.book, d.create, d.ammImpl) = (a[6], a[7], a[8], a[9], a[10], a[11]);



        d.bootstrap = _create2Once(SALT_PROXY_BOOTSTRAP, _bootstrapInitCode(deployer));
        d.floorAmm = _create2Once(s.ammProxy, _proxyInitCode(d.bootstrap));


        (bool upgraded,) = d.floorAmm.staticcall(abi.encodeCall(IFloorAmm.authority, ()));
        if (!upgraded) {
            UUPSUpgradeable(d.floorAmm).upgradeToAndCall(
                d.ammImpl, abi.encodeCall(IFloorAmm.initialize, (deployer, deployer, deployer, deployer))
            );
        }
    }




    function _coreInitCode(uint256 i, address deployer, address[12] memory a) internal pure returns (bytes memory) {
        if (i < 2) {
            address[] memory proposers = new address[](1);
            proposers[0] = deployer;
            address[] memory executors = new address[](1);
            uint256 delay = i == 0 ? INITIAL_DELAY : GOVERNANCE_DELAY;
            return abi.encodePacked(type(TimelockController).creationCode, abi.encode(delay, proposers, executors, address(0)));
        }
        if (i == 2) return type(FloorTokenIndexed).creationCode;
        if (i == 3) return type(FloorAmmGovV2).creationCode;
        if (i == 4) return abi.encodePacked(type(FloorAmmViewsV2).creationCode, abi.encode(a[3]));
        if (i == 5) return abi.encodePacked(type(FloorAmmClaimsV2).creationCode, abi.encode(a[4]));
        if (i == 6) return abi.encodePacked(type(FloorAmmRegistryV2).creationCode, abi.encode(a[5]));
        if (i == 7) return type(FloorBuyEngine).creationCode;
        if (i == 8) return type(FloorSellEngine).creationCode;
        if (i == 9) return abi.encodePacked(type(FloorBookEngine).creationCode, abi.encode(a[7], a[8]));
        if (i == 10) return abi.encodePacked(type(FloorAmmCreateV2).creationCode, abi.encode(a[2], a[9], a[6]));
        return abi.encodePacked(type(FloorAmmV2).creationCode, abi.encode(a[9], a[10]));
    }



    function _predictCore(address deployer, bytes32[12] memory core) internal pure returns (address[12] memory a) {
        for (uint256 i; i < 12; ++i) {
            a[i] = _create2Address(core[i], keccak256(_coreInitCode(i, deployer, a)));
        }
    }


    function _bootstrapInitCode(address deployer) internal pure returns (bytes memory) {
        return abi.encodePacked(type(FloorProxyBootstrap).creationCode, abi.encode(deployer));
    }


    function _proxyInitCode(address bootstrap) internal pure returns (bytes memory) {
        return abi.encodePacked(type(ERC1967Proxy).creationCode, abi.encode(bootstrap, bytes("")));
    }


    function _create2Address(bytes32 salt, bytes32 initCodeHash) internal pure returns (address) {
        return address(uint160(uint256(keccak256(abi.encodePacked(bytes1(0xff), FLOOR_CREATE2_FACTORY, salt, initCodeHash)))));
    }


    function _proxyInitCodeHash(address deployer) internal pure returns (bytes32) {
        return keccak256(_proxyInitCode(_create2Address(SALT_PROXY_BOOTSTRAP, keccak256(_bootstrapInitCode(deployer)))));
    }


    function _predictAmmProxy(address deployer, bytes32 proxySalt) internal pure returns (address) {
        return _create2Address(proxySalt, _proxyInitCodeHash(deployer));
    }


    function _create2Once(bytes32 salt, bytes memory initCode) internal returns (address a) {
        a = _create2Address(salt, keccak256(initCode));
        if (a.code.length != 0) return a;
        (bool ok, bytes memory r) = FLOOR_CREATE2_FACTORY.call(abi.encodePacked(salt, initCode));
        if (!ok || r.length != 20 || address(bytes20(r)) != a) revert Create2Failed();
    }


    function _upgraderCall(address floorAmm, address timelock) internal pure returns (address target, bytes memory payload) {
        return (floorAmm, abi.encodeCall(IFloorAmm.setTimelock, (timelock)));
    }



    function _acceptCall(address floorAmm) internal pure returns (address target, bytes memory payload) {
        return (floorAmm, abi.encodeCall(IFloorAmm.acceptAuthority, ()));
    }


    function _raiseDelayCall(address timelock) internal pure returns (address target, bytes memory payload) {
        return (timelock, abi.encodeCall(TimelockController.updateDelay, (FINAL_DELAY)));
    }
}
