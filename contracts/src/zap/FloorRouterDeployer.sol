// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {FloorRouter} from "../FloorRouter.sol";
import {IFloorAmm} from "../interfaces/IFloorAmm.sol";
import {ZapFamily} from "./ZapFamily.sol";






contract FloorRouterDeployer {

    bytes internal constant PROXY_INITCODE = hex"67363d3d37363d34f03d5260086018f3";
    bytes32 internal constant PROXY_INITCODE_HASH = keccak256(PROXY_INITCODE);

    IFloorAmm public immutable floorAmm;

    address public authority;

    address public pendingAuthority;

    mapping(address router => address instance) public instanceOfRouter;

    mapping(address instance => uint8 family) public familyOf;

    error NotAuthority();
    error NotPendingAuthority();
    error RouterHasInstance(address instance);
    error SlotTaken(address instance);
    error DeployFailed();
    error BadFamily();


    error RouterIsFloorAmm();

    event RouterDeployed(bytes32 indexed slot, address indexed router, uint8 indexed family, address instance);
    event AuthorityTransferStarted(address indexed authority, address indexed pending);
    event AuthorityTransferred(address indexed previous, address indexed authority);

    constructor(IFloorAmm floorAmm_, address authority_) {
        floorAmm = floorAmm_;
        authority = authority_;
    }


    function transferAuthority(address pending) external {
        if (msg.sender != authority) revert NotAuthority();
        pendingAuthority = pending;
        emit AuthorityTransferStarted(msg.sender, pending);
    }


    function acceptAuthority() external {
        if (msg.sender != pendingAuthority || msg.sender == address(0)) revert NotPendingAuthority();
        address previous = authority;
        authority = msg.sender;
        pendingAuthority = address(0);
        emit AuthorityTransferred(previous, msg.sender);
    }


    function deploy(bytes32 slot, address router, uint8 family) external returns (address instance) {
        if (msg.sender != authority) revert NotAuthority();
        if (family == 0 || family > ZapFamily.LAST) revert BadFamily();
        if (router == address(floorAmm)) revert RouterIsFloorAmm();
        if (instanceOfRouter[router] != address(0)) revert RouterHasInstance(instanceOfRouter[router]);
        instance = instanceOf(slot);
        if (instance.code.length != 0) revert SlotTaken(instance);
        bytes32 salt = _salt(slot);
        bytes memory proxyCode = PROXY_INITCODE;
        address proxy;
        assembly ("memory-safe") {
            proxy := create2(0, add(proxyCode, 0x20), mload(proxyCode), salt)
        }
        if (proxy == address(0)) revert SlotTaken(instance);
        (bool ok,) =
            proxy.call(abi.encodePacked(type(FloorRouter).creationCode, abi.encode(address(floorAmm), router)));
        if (!ok || instance.code.length == 0) revert DeployFailed();
        instanceOfRouter[router] = instance;
        familyOf[instance] = family;
        emit RouterDeployed(slot, router, family, instance);
    }


    function instanceOf(bytes32 slot) public view returns (address) {
        address proxy = address(
            uint160(uint256(keccak256(abi.encodePacked(bytes1(0xff), address(this), _salt(slot), PROXY_INITCODE_HASH))))
        );
        return address(uint160(uint256(keccak256(abi.encodePacked(hex"d694", proxy, hex"01")))));
    }

    function _salt(bytes32 slot) internal pure returns (bytes32) {
        return keccak256(abi.encode("floor-router.v1.FloorRouter", slot));
    }
}
