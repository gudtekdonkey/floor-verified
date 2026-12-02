// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IFloorBuyEngine} from "./IFloorTradeEngines.sol";
import {FloorBookStorage as S} from "../storage/FloorBookStorage.sol";
import {FloorBookWalk as W} from "./book/FloorBookWalk.sol";
import {FloorBookStore as St} from "./book/FloorBookStore.sol";
import {FloorSplitRelay as SR} from "./book/FloorSplitRelay.sol";



contract FloorBuyEngine is IFloorBuyEngine {
    function _buy(S.LaunchV2 storage L, uint256 gross, uint256 minTokens)
        internal
        view
        returns (W.Book memory b, W.BookBuy memory r)
    {
        b = St.load(L);
        r = SR.buy(b, gross, minTokens, St.row(L));
    }



    function buy(uint256 id, uint256 gross, uint256 minTokens, bool commit) external payable returns (W.BookBuy memory) {
        S.LaunchV2 storage L = S.layout().launches[id];
        (W.Book memory b, W.BookBuy memory r) = _buy(L, gross, minTokens);

        if (commit) St.commit(L, b);
        _ret(r);
    }



    function _ret(W.BookBuy memory r) private pure {
        assembly ("memory-safe") {
            let o := mload(0x40)
            mcopy(o, r, 0x80)
            mcopy(add(o, 0x80), mload(add(r, 0x80)), 0xa0)
            mcopy(add(o, 0x120), add(r, 0xa0), 0x100)
            let sp := mload(add(r, 0x1a0))
            mcopy(add(o, 0x220), sp, 0xc0)
            mcopy(add(o, 0x2e0), mload(add(sp, 0xc0)), 0x80)
            mstore(add(o, 0x360), mload(add(sp, 0xe0)))
            mcopy(add(o, 0x380), mload(add(r, 0x1c0)), 0xe0)
            return(o, 0x460)
        }
    }
}
