// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IFloorSellEngine, TradeAfter} from "./IFloorTradeEngines.sol";
import {FloorBookStorage as S} from "../storage/FloorBookStorage.sol";
import {FloorBookWalk as W} from "./book/FloorBookWalk.sol";
import {FloorBookStore as St} from "./book/FloorBookStore.sol";
import {FloorSplitRelay as SR} from "./book/FloorSplitRelay.sol";



contract FloorSellEngine is IFloorSellEngine {
    function _sell(S.LaunchV2 storage L, uint256 tokens, uint256 minOut)
        internal
        view
        returns (W.Book memory b, W.BookSell memory r)
    {
        b = St.load(L);
        r = SR.sell(b, tokens, minOut, St.row(L));
    }



    function sell(uint256 id, uint256 tokens, uint256 minOut, bool commit)
        external
        payable
        returns (W.BookSell memory r, TradeAfter memory a)
    {
        S.LaunchV2 storage L = S.layout().launches[id];
        W.Book memory b;
        (b, r) = _sell(L, tokens, minOut);
        if (commit) {
            St.commit(L, b);
            a = St.summary(L, b);
        }
    }


    function relayBook(uint256 id) external returns (bool nothing) {
        S.LaunchV2 storage L = S.layout().launches[id];
        W.Book memory b = St.load(L);
        W.SplitRow memory row = St.row(L);
        bytes32 h = keccak256(abi.encode(b));
        (, nothing) = SR.relayBook(b, W.circ(b, row));

        if (!nothing) nothing = keccak256(abi.encode(b)) == h;
        if (!nothing) St.commit(L, b);
    }
}
