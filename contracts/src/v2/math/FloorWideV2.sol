// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;






library FloorWideV2 {

    function mulDiv(uint256 x, uint256 y, uint256 d, bool up) internal pure returns (uint256 r) {
        assembly ("memory-safe") {
            let mm := mulmod(x, y, not(0))
            let p0 := mul(x, y)
            let p1 := sub(sub(mm, p0), lt(mm, p0))
            switch p1
            case 0 {
                if iszero(d) {
                    mstore(0x00, 0x4e487b71)
                    mstore(0x20, 0x12)
                    revert(0x1c, 0x24)
                }
                r := div(p0, d)
            }
            default {
                if iszero(gt(d, p1)) {
                    mstore(0x00, 0x4e487b71)
                    mstore(0x20, add(0x11, iszero(d)))
                    revert(0x1c, 0x24)
                }
                let rem := mulmod(x, y, d)
                p1 := sub(p1, gt(rem, p0))
                p0 := sub(p0, rem)
                let twos := and(d, sub(0, d))
                let dd := div(d, twos)
                p0 := div(p0, twos)
                twos := add(div(sub(0, twos), twos), 1)
                p0 := or(p0, mul(p1, twos))
                let inv := xor(mul(3, dd), 2)
                inv := mul(inv, sub(2, mul(dd, inv)))
                inv := mul(inv, sub(2, mul(dd, inv)))
                inv := mul(inv, sub(2, mul(dd, inv)))
                inv := mul(inv, sub(2, mul(dd, inv)))
                inv := mul(inv, sub(2, mul(dd, inv)))
                inv := mul(inv, sub(2, mul(dd, inv)))
                r := mul(p0, inv)
            }
            if up {
                if mulmod(x, y, d) {
                    if iszero(not(r)) {
                        mstore(0x00, 0x4e487b71)
                        mstore(0x20, 0x11)
                        revert(0x1c, 0x24)
                    }
                    r := add(r, 1)
                }
            }
        }
    }


    function mulShr(uint256 x, uint256 y, uint256 k, bool up) internal pure returns (uint256 r) {
        assembly ("memory-safe") {
            let mm := mulmod(x, y, not(0))
            let p0 := mul(x, y)
            let p1 := sub(sub(mm, p0), lt(mm, p0))
            if iszero(gt(shl(k, 1), p1)) {
                mstore(0x00, 0x4e487b71)
                mstore(0x20, 0x11)
                revert(0x1c, 0x24)
            }
            r := or(shl(sub(256, k), p1), shr(k, p0))
            if up {
                if and(p0, sub(shl(k, 1), 1)) {
                    if iszero(not(r)) {
                        mstore(0x00, 0x4e487b71)
                        mstore(0x20, 0x11)
                        revert(0x1c, 0x24)
                    }
                    r := add(r, 1)
                }
            }
        }
    }


    function divR(uint256 x, uint256 d, bool up) internal pure returns (uint256 r) {
        assembly ("memory-safe") {
            if iszero(d) {
                mstore(0x00, 0x4e487b71)
                mstore(0x20, 0x12)
                revert(0x1c, 0x24)
            }
            r := add(div(x, d), and(iszero(iszero(up)), gt(mod(x, d), 0)))
        }
    }
}
