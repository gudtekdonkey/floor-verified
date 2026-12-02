// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;


uint8 constant KIND_TRADE = 0;
uint8 constant KIND_TEAM_BUY = 1;
uint8 constant KIND_TEAM_SHARE = 2;







interface IFloorBookEngine {

    struct BuyOut {
        uint256 tokensOut;
        uint256 spent;
        uint256 refund;
        uint128 sqrtAfter;
        uint8 steps;
        bool budgetHit;
        bool graduatedNow;
    }


    struct SellOut {
        uint256 quoteOut;
        uint256 tokensTaken;
        uint256 unfilled;
        uint128 sqrtAfter;
        uint8 steps;
    }



    struct SellEv {
        uint256 gross;
        uint256[5] fees;
        uint256 traderRef;
        uint256 creatorRef;
        uint128 sqrtBefore;
        uint128 sqrtF;
        uint256 floor;
        uint256 cushion;
        uint256 sCirc;
        uint256 bidMoney;
    }




    function buy(uint256 id, uint256 gross, uint256 minTokensOut, address beneficiary, address payer, uint8 kind)
        external
        payable
        returns (BuyOut memory);



    function sell(uint256 id, uint256 tokensIn, uint256 minQuoteOut, address beneficiary, address payer)
        external
        returns (SellOut memory, SellEv memory);



    function simBuy(uint256 id, uint256 gross, address beneficiary) external payable returns (BuyOut memory);

    function simSell(uint256 id, uint256 tokensIn, address beneficiary) external returns (SellOut memory);



    function teamShareBuy(uint256 id, address member, uint256 amount, uint256 minTokensOut) external returns (BuyOut memory);


    function creditBacking(uint256 id, uint256 amount) external payable;



    function heldIn(address x) external view returns (uint256);



    function relayBook(uint256 id) external returns (bool nothing);
}
