// SPDX-License-Identifier: MIT
pragma solidity ^0.8.26;

import {ZapFamily} from "../src/zap/ZapFamily.sol";









library FloorZapConfig {
    struct Instance {
        uint256 chainId;
        bytes32 slot;
        address router;
        uint8 family;
    }

    uint256 internal constant ETHEREUM = 1;
    uint256 internal constant BASE = 8453;
    uint256 internal constant BSC = 56;
    uint256 internal constant ARBITRUM = 42161;
    uint256 internal constant HYPEREVM = 999;
    uint256 internal constant ROBINHOOD = 4663;
    uint256 internal constant ARC = 5042;
    uint256 internal constant ELYSIUM = 99901;

    bytes32 internal constant UNISWAP_UR = "uniswap-ur";
    bytes32 internal constant AERODROME_UR = "aerodrome-ur";
    bytes32 internal constant PANCAKE_UR = "pancake-ur";
    bytes32 internal constant PRJX = "prjx";
    bytes32 internal constant NEST = "nest";
    bytes32 internal constant RAMSES_UR = "ramses-ur";
    bytes32 internal constant HYPERSWAP = "hyperswap";

    uint256 internal constant COUNT = 15;

    function all() internal pure returns (Instance[] memory xs) {
        xs = new Instance[](COUNT);
        uint8 ur = ZapFamily.UNIVERSAL;

        xs[0] = Instance(ETHEREUM, UNISWAP_UR, 0x4C82D1fBFe28C977cBB58D8C7FF8FCF9F70a2cCA, ur);

        xs[1] = Instance(BASE, AERODROME_UR, 0xC5b6786D7B64767D775877b0B6A319AD946B11B5, ur);
        xs[2] = Instance(BASE, UNISWAP_UR, 0xFdf682F51FE81Aa4898F0AE2163d8A55c127fbC7, ur);
        xs[3] = Instance(BASE, PANCAKE_UR, 0xd9C500DfF816a1Da21A48A732d3498Bf09dc9AEB, ur);

        xs[4] = Instance(BSC, PANCAKE_UR, 0xd9C500DfF816a1Da21A48A732d3498Bf09dc9AEB, ur);
        xs[5] = Instance(BSC, UNISWAP_UR, 0x8B844f885672f333Bc0042cB669255f93a4C1E6b, ur);

        xs[6] = Instance(ARBITRUM, UNISWAP_UR, 0x8B844f885672f333Bc0042cB669255f93a4C1E6b, ur);


        xs[7] = Instance(HYPEREVM, PRJX, 0x1EbDFC75FfE3ba3de61E7138a3E8706aC841Af9B, ZapFamily.V3);
        xs[8] = Instance(HYPEREVM, NEST, 0xaA26B8e5Cadd04430c32787eCC3AA325e99681e9, ZapFamily.ALGEBRA);
        xs[9] = Instance(HYPEREVM, RAMSES_UR, 0xc43b33b5DF826A48DAE764817647824ED4f476a7, ur);
        xs[10] = Instance(HYPEREVM, HYPERSWAP, 0x6D99e7f6747AF2cDbB5164b6DD50e40D4fDe1e77, ZapFamily.V3);

        xs[11] = Instance(ROBINHOOD, UNISWAP_UR, 0x8876789976dEcBfCbBbe364623C63652db8C0904, ur);
        xs[12] = Instance(ROBINHOOD, RAMSES_UR, 0xbFbb2BCBc9dfFA029C27A249ae9BE031E1d83b1C, ur);

        xs[13] = Instance(ARC, UNISWAP_UR, 0x4fcA4a51Ab4F23A7447b3284fBd7D73289A89Fb1, ur);


        xs[14] = Instance(ELYSIUM, UNISWAP_UR, 0xA13f7611115752DEB2B13813BDDE16A5073e4b45, ur);
    }


    function forChain(uint256 chainId) internal pure returns (Instance[] memory out) {
        Instance[] memory xs = all();
        uint256 n;
        for (uint256 i; i < xs.length; ++i) {
            if (xs[i].chainId == chainId) ++n;
        }
        out = new Instance[](n);
        n = 0;
        for (uint256 i; i < xs.length; ++i) {
            if (xs[i].chainId == chainId) out[n++] = xs[i];
        }
    }
}
