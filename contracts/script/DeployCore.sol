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
import {FloorAmmOfficeV2} from "../src/v2/FloorAmmOfficeV2.sol";
import {FloorAmmAgencyV2} from "../src/v2/FloorAmmAgencyV2.sol";
import {FloorBookEngine} from "../src/v2/engines/FloorBookEngine.sol";
import {FloorBuyEngine} from "../src/v2/engines/FloorBuyEngine.sol";
import {FloorSellEngine} from "../src/v2/engines/FloorSellEngine.sol";
import {IFloorBookEngine} from "../src/v2/engines/IFloorBookEngine.sol";
import {FloorTokenIndexedV2} from "../src/v2/token/FloorTokenIndexedV2.sol";
import {FloorProxyBootstrap} from "./FloorProxyBootstrap.sol";

import {FLOOR_ZAP_DEPLOYER_SALT, FLOOR_ROUTER_DEPLOYER_SALT} from "./DeploySalts.sol";
import {floorRouterDeployerAddress} from "./RouterDeployerAddress.sol";
import {IFloorRouterDeployerV2} from "../src/v2/FloorAmmV2.sol";

















abstract contract DeployCore {

    bytes32 internal constant AMM_PROXY_SALT_MINED = 0x0000000000000000000000000000000000000000000000000000000000000000;

    address internal constant FLOOR_CREATE2_FACTORY = 0x4e59b44847b379578588920cA78FbF26c0B4956C;


    uint256 internal constant INITIAL_DELAY = 10 minutes;
    uint256 internal constant FINAL_DELAY = 1 weeks;

    uint256 internal constant GOVERNANCE_DELAY = 1 hours;









    bytes32 internal constant SALT_TIMELOCK = 0xee0c9e584b5779dc098b619b88b51c4be16464d5d24161e881d609948c30b721;
    bytes32 internal constant SALT_GOV_TIMELOCK = 0xf27888549626311dfc4c4996c4614afcf0ae42652044ddbef48e4dfffe9db1ef;
    bytes32 internal constant SALT_TOKEN_IMPL = 0xd365ac841de0a3fc4b5b34ff0a11a94e79c1006b21624ad0706c9982ca5b7028;
    bytes32 internal constant SALT_GOV = 0x632f6a39417befc9fb0b93430c810d058a20be4df97bcd7f765a2367f0e71106;
    bytes32 internal constant SALT_VIEWS = 0xb32da4bb4ab7e86a373aa51e7d2619523d4a7e7f4d6e4b8b4c0798011dd4acfc;
    bytes32 internal constant SALT_CLAIMS = 0x4101bbaedc39a8a59bef054d2c0bb3975e2a8f1a80b8c85078ec43a451efa9f9;
    bytes32 internal constant SALT_REGISTRY = 0x115ac107162d8cf3a37a094cab10193380e1a580ba2bdd9d06fae2d722adc088;


    bytes32 internal constant SALT_BUY = 0x135d5a6869c34f86b55fafd45662eb3bd4a290ae94fd3512bac3116801d6ee24;
    bytes32 internal constant SALT_SELL = 0xc417cb6f9694b15d74c22f92a366d2e7262b1fc71557b79b8401f4077d7ee436;
    bytes32 internal constant SALT_BOOK = 0x757a81c2fa83f9372e6ee8a06b680bfd06217f732f092c3bf1b8d3bcf2b7e5b3;
    bytes32 internal constant SALT_CREATE = 0xba7ef010951758e7fdbf84ca607e907bf0754c1a34cd85990c77833b8495a9cc;
    bytes32 internal constant SALT_AMM_IMPL = 0x86c863e4f6a045903d24daae1fc9afe5207e18b62bf5b88fc504dd22a9f0ae5d;

    bytes32 internal constant SALT_PROXY_BOOTSTRAP = keccak256("floor-amm.v2.proxy-bootstrap");





    bytes32 internal constant SALT_OFFICE = 0x4259a3159adf6147dfeed2a8f7344f09ae6005f94766651a32303c9b11970b00;




    bytes32 internal constant SALT_AMM_PROXY = 0xd64816249a894c27d30998149221983ee31955070bc6d7067ab809c30e87e9b9;






    bytes32 internal constant SALT_AGENCY = 0xdc2a1812ab6a8c584430c79dd5756d7b8af24933186231e1ae431f0d72e28e81;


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

        address office;

        address agency;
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
            _deployHopBefore(i, a);
            a[i] = _create2Once(s.core[i], _coreInitCode(i, deployer, a));
        }
        (d.office, d.agency) = (_officeAddress(a), _agencyAddress(a));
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
        if (i == 2) return type(FloorTokenIndexedV2).creationCode;
        if (i == 3) return type(FloorAmmGovV2).creationCode;
        if (i == 4) return _viewsInitCode(_officeAddress(a));
        if (i == 5) return abi.encodePacked(type(FloorAmmClaimsV2).creationCode, abi.encode(_agencyAddress(a)));
        if (i == 6) return abi.encodePacked(type(FloorAmmRegistryV2).creationCode, abi.encode(a[5]));
        if (i == 7) return type(FloorBuyEngine).creationCode;
        if (i == 8) return type(FloorSellEngine).creationCode;
        if (i == 9) return abi.encodePacked(type(FloorBookEngine).creationCode, abi.encode(a[7], a[8]));
        if (i == 10) return abi.encodePacked(type(FloorAmmCreateV2).creationCode, abi.encode(a[2], a[9], a[6]));
        return abi.encodePacked(type(FloorAmmV2).creationCode, abi.encode(a[9], a[10], _routerDeployerOf(deployer)));
    }




    function _routerDeployerOf(address deployer) internal pure returns (IFloorRouterDeployerV2) {
        return IFloorRouterDeployerV2(floorRouterDeployerAddress(_predictAmmProxy(deployer, SALT_AMM_PROXY), deployer));
    }


    function _agencyInitCode(address views) internal pure returns (bytes memory) {
        return abi.encodePacked(type(FloorAmmAgencyV2).creationCode, abi.encode(views));
    }


    function _viewsInitCode(address office) internal pure returns (bytes memory) {
        return abi.encodePacked(type(FloorAmmViewsV2).creationCode, abi.encode(office));
    }


    function _officeAddress(address[12] memory a) internal pure returns (address) {
        return _predictOffice(a[3]);
    }


    function _agencyAddress(address[12] memory a) internal pure returns (address) {
        return _create2Address(SALT_AGENCY, keccak256(_agencyInitCode(a[4])));
    }




    function _deployHopBefore(uint256 i, address[12] memory a) internal returns (address) {
        if (i == 4) return _create2Once(SALT_OFFICE, _officeInitCode(a[3]));
        if (i == 5) return _create2Once(SALT_AGENCY, _agencyInitCode(a[4]));
        return address(0);
    }



    function _unminedHopSalt() internal pure returns (string memory) {
        if (SALT_OFFICE == keccak256("floor-amm.v2.office-module")) return "office-module";
        if (SALT_AGENCY == keccak256("floor-amm.v2.agency-module")) return "agency-module";
        return "";
    }



    function _predictCore(address deployer, bytes32[12] memory core) internal pure returns (address[12] memory a) {
        for (uint256 i; i < 12; ++i) {
            a[i] = _create2Address(core[i], keccak256(_coreInitCode(i, deployer, a)));
        }
    }



    function _officeInitCode(address gov) internal pure returns (bytes memory) {
        return abi.encodePacked(type(FloorAmmOfficeV2).creationCode, abi.encode(gov));
    }


    function _predictOffice(address gov) internal pure returns (address) {
        return _create2Address(SALT_OFFICE, keccak256(_officeInitCode(gov)));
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
