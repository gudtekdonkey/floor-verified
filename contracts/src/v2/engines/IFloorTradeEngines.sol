// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {FloorBookWalk as W} from "./book/FloorBookWalk.sol";


struct TradeAfter {
    uint256 sqrtP;
    uint256 sqrtF;
    uint256 floor;
    uint256 cushion;
    uint256 sCirc;
    uint256 bidMoney;
}








interface IFloorBuyEngine {



    function buy(uint256 id, uint256 gross, uint256 minTokens, bool commit) external payable returns (W.BookBuy memory);
}

interface IFloorSellEngine {


    function sell(uint256 id, uint256 tokens, uint256 minOut, bool commit)
        external
        payable
        returns (W.BookSell memory, TradeAfter memory);



    function relayBook(uint256 id) external returns (bool nothing);
}
