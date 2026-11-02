// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IFloorBuyEngine, TradeAfter} from "./IFloorTradeEngines.sol";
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



    function buy(uint256 id, uint256 gross, uint256 minTokens, bool commit)
        external
        payable
        returns (W.BookBuy memory r, TradeAfter memory a)
    {
        S.LaunchV2 storage L = S.layout().launches[id];
        W.Book memory b;
        (b, r) = _buy(L, gross, minTokens);
        if (commit) {
            St.commit(L, b);
            a = St.summary(L, b);
        }
    }
}
