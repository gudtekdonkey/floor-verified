// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.26;



library FloorFixed {
    uint256 private constant U128_MAX = type(uint128).max;
    uint256 private constant ONE_127 = 1 << 127;


    error VaultShareOutOfRange();

    error Zero();

    error Overflow();


    bytes private constant K =
        hex"b504f333f9de6484597d89b3754abe9f9837f0518db8a96f46ad23182e42f6f6"
        hex"8b95c1e3ea8bd6e6fbe4628758a53c9085aac367cc487b14c5c95b8c2154c1b2"
        hex"82cd8698ac2ba1d73e2a475b46520bff8164d1f3bc0307737be56527bd14def4"
        hex"80b1ed4fd999ab6c25335719b6e6fd208058d7d2d5e5f6b094d589f608ee4aa2"
        hex"802c6436d0e04f50ff8ce94a6797b3ce8016302f174676283690dfe44d11d008"
        hex"800b179c82028fd0945e54e2ae18f2f080058baf7fee3b5d1c718b38e549cb93"
        hex"8002c5d00fdcfcb6b6566a58c048be1f800162e61bed4a48e84c2e1a463473d9"
        hex"8000b17292f702a3aa22beacca949013800058b92abbae02030c5fa5256f41fe"
        hex"80002c5c8dade4d71776c0f4dbea67d68000162e44eaf636526be456600bdbe4"
        hex"80000b1721fa7c188307016c1cd4e8b68000058b90de7e4cecfc487503488bb1"
        hex"800002c5c8678f36cbfce50a6de60b1480000162e431db9f80b2347b5d62e516"
        hex"800000b1721872d0c7b08cf1e011415280000058b90c1aa8a5c3736cb77e8dff"
        hex"8000002c5c8605a4635f2efc2362d978800000162e4300e635cf4a109e3939bd"
        hex"8000000b17217ff81bef9c551590cf83800000058b90bfdd4e39cd52c0cfa27c"
        hex"80000002c5c85fe6f72d669e0e76e4118000000162e42ff18f9ad35186d0df28"
        hex"80000000b17217f84cce71aa0dcfffe78000000058b90bfc07a77ad56ed22aaa"
        hex"800000002c5c85fdfc23cdead40da8d680000000162e42fefc25eb1571853a66"
        hex"800000000b17217f7d97f692baacded580000000058b90bfbead3b8b5dd254d7"
        hex"8000000002c5c85fdf4eedd62f084e67800000000162e42fefa58aef378bf586"
        hex"8000000000b17217f7d24a78a3c7ef02800000000058b90bfbe9067c93e474a6"
        hex"80000000002c5c85fdf47b8e5a72599f8000000000162e42fefa3bdb315934a2"
        hex"80000000000b17217f7d1d7299b49c468000000000058b90bfbe8e9a8d1c4ea0"
        hex"800000000002c5c85fdf4745969ea76f80000000000162e42fefa3a0df5373bf"
        hex"800000000000b17217f7d1cff4aac1e180000000000058b90bfbe8e7db95a2f1"
        hex"8000000000002c5c85fdf473e61ae1f8800000000000162e42fefa39f121751c"
        hex"8000000000000b17217f7d1cf815bb96800000000000058b90bfbe8e7bec1e0d"
        hex"80000000000002c5c85fdf473dee5f178000000000000162e42fefa39ef5438f"
        hex"80000000000000b17217f7d1cf7a26c88000000000000058b90bfbe8e7bcf4a4"
        hex"800000000000002c5c85fdf473de72a280000000000000162e42fefa39ef3765"
        hex"800000000000000b17217f7d1cf79b3780000000000000058b90bfbe8e7bcd7d"
        hex"8000000000000002c5c85fdf473de6b6800000000000000162e42fefa39ef359"
        hex"8000000000000000b17217f7d1cf79ac800000000000000058b90bfbe8e7bcd6";


    function _u128(uint256 v) private pure returns (uint256) {
        if (v > U128_MAX) revert Overflow();
        return v;
    }


    function log2X64(uint256 n) internal pure returns (uint256) {
        if (n == 0) revert Zero();
        _u128(n);
        uint256 msb = _msb(n);

        uint256 m = n << (127 - msb);
        uint256 frac;

        assembly ("memory-safe") {
            for { let i := 64 } i {} {
                i := sub(i, 4)
                let p := mul(m, m)
                let b := shr(255, p)
                frac := or(frac, shl(add(i, 3), b))
                m := shr(add(127, b), p)
                p := mul(m, m)
                b := shr(255, p)
                frac := or(frac, shl(add(i, 2), b))
                m := shr(add(127, b), p)
                p := mul(m, m)
                b := shr(255, p)
                frac := or(frac, shl(add(i, 1), b))
                m := shr(add(127, b), p)
                p := mul(m, m)
                b := shr(255, p)
                frac := or(frac, shl(i, b))
                m := shr(add(127, b), p)
            }
        }
        return (msb << 64) | frac;
    }



    function exp2X64(uint256 y) internal pure returns (uint256) {
        _u128(y);
        uint256 intPart = y >> 64;
        if (intPart >= 64) revert Overflow();
        bytes memory k = K;
        uint256 r = ONE_127;


        assembly ("memory-safe") {
            let p := add(k, 32)
            for { let bit := shl(63, 1) } bit {
                bit := shr(4, bit)
                p := add(p, 64)
            } {
                if and(y, bit) { r := shr(127, mul(r, shr(128, mload(p)))) }
                if and(y, shr(1, bit)) { r := shr(127, mul(r, shr(128, mload(add(p, 16))))) }
                if and(y, shr(2, bit)) { r := shr(127, mul(r, shr(128, mload(add(p, 32))))) }
                if and(y, shr(3, bit)) { r := shr(127, mul(r, shr(128, mload(add(p, 48))))) }
            }
            mstore(0x40, k)
        }
        return r >> (63 - intPart);
    }


    function _msb(uint256 n) internal pure returns (uint256 r) {
        assembly ("memory-safe") {
            r := shl(7, lt(0xffffffffffffffffffffffffffffffff, n))
            r := or(r, shl(6, lt(0xffffffffffffffff, shr(r, n))))
            r := or(r, shl(5, lt(0xffffffff, shr(r, n))))
            r := or(r, shl(4, lt(0xffff, shr(r, n))))
            r := or(r, shl(3, lt(0xff, shr(r, n))))
            r := or(r, shl(2, lt(0xf, shr(r, n))))
            r := or(r, shl(1, lt(0x3, shr(r, n))))
            r := or(r, lt(0x1, shr(r, n)))
        }
    }
}
