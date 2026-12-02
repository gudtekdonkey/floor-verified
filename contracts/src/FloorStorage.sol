// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.26;

import {IFloorAmm} from "./interfaces/IFloorAmm.sol";
import {IRegistries} from "./interfaces/IRegistries.sol";
import {FloorRewards} from "./libraries/FloorRewards.sol";





abstract contract FloorStorage {


    address internal constant NATIVE_QUOTE = address(0);
    uint256 internal constant BPS = 10_000;

    uint256 internal constant TOTAL_SUPPLY = 1_000_000_000e18;

    uint256 internal constant CREATOR_LOCK = 1 days;


    bytes32 internal constant LAYOUT_SLOT = 0x974b369374a6959694b738c72b1bfc72598eb6e88c2e8a213119be991ebc7c00;

    bytes32 internal constant LOCK_TSLOT = 0x974b369374a6959694b738c72b1bfc72598eb6e88c2e8a213119be991ebc7cf0;



    struct Layout {
        address authority;
        address pendingAuthority;
        address timelock;
        address referralAuthority;

        bool createPaused;
        uint8 version;
        address[] quoteList;
        mapping(address => IRegistries.QuoteEntry) quotes;

        mapping(address => QuoteRisk) risk;

        address treasury;

        uint256 nativeCreateFee;

        address priceUpdater;


        bytes32[3] metadataBase;
        uint8 metadataBaseLen;


        uint16 dealFeeCapBps;
    }


    struct QuoteRisk {

        uint128 cap;

        uint32 shortIns;

        uint32 failedOuts;
        uint64 lastFailBlock;
    }



    function _s() internal pure returns (Layout storage l) {
        assembly ("memory-safe") {
            l.slot := LAYOUT_SLOT
        }
    }


    modifier nonReentrant() {
        bytes32 t = LOCK_TSLOT;
        uint256 held;
        assembly ("memory-safe") {
            held := tload(t)
        }
        if (held != 0) revert IFloorAmm.Reentrancy();
        assembly ("memory-safe") {
            tstore(t, 1)
        }
        _;
        assembly ("memory-safe") {
            tstore(t, 0)
        }
    }

    modifier onlyAuthority() {
        if (msg.sender != _s().authority) revert IFloorAmm.NotAuthority();
        _;
    }

    function _deadline(uint256 deadline) internal view {
        if (deadline != 0 && block.timestamp > deadline) revert IFloorAmm.Expired();
    }



    function _u128(uint256 v) internal pure returns (uint128) {
        if (v > type(uint128).max) revert IFloorAmm.Overflow();
        return uint128(v);
    }

    function _min(uint256 a, uint256 b) internal pure returns (uint256) {
        return a < b ? a : b;
    }


    function _blockNumber() internal view returns (uint256 n) {
        uint256 c = block.chainid;

        if (c == 42_161 || c == 42_170 || c == 421_614 || c == 4_663 || c == 46_630) {
            (bool ok, bytes memory r) = address(0x64).staticcall{gas: 30_000}(abi.encodeWithSignature("arbBlockNumber()"));
            if (ok && r.length == 32) return abi.decode(r, (uint256));
        }
        return block.number;
    }


    function _owedIn(address x) internal view returns (uint256) {
        FloorRewards.Store storage r = FloorRewards.store();
        return r.owedTotal[x] + r.bucket[x] + r.holderBucket[x];
    }
}
