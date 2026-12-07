// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {IERC20Permit} from "@openzeppelin/contracts/token/ERC20/extensions/IERC20Permit.sol";
import {IFloorAmm} from "../interfaces/IFloorAmm.sol";
import {FloorBookStorage as S} from "./storage/FloorBookStorage.sol";
import {FloorSlotV2 as Sl} from "./FloorSlotV2.sol";
import {FloorSqrtV2 as Sq} from "./math/FloorSqrtV2.sol";
import {FloorTeamBuyV2} from "./FloorTeamBuyV2.sol";


interface IFloorBurnV2 {
    function burn(uint256 amount) external;
    function burnFrom(address from, uint256 amount) external;
    function circulatingOf(uint256 launchId) external view returns (uint256 sCirc, uint256 sBelow, uint256 dead);
}



abstract contract FloorAmmBurnV2 is FloorTeamBuyV2 {




    event TokensBurnedV2(
        uint256 indexed launchId,
        address indexed wallet,
        uint8 role,
        uint8 place,
        uint256 fromTeamBuy,
        uint256 fromWallet,
        uint256 balanceBefore,
        uint256 owedAfter,
        uint256[10] split,
        uint256 supply,
        uint256 sOut,
        uint256 floorAfterX64,
        uint256 fromShareBought
    );

    function burnTeamV2(uint256 launchId, uint8 place, uint256 amount) external nonReentrant {
        if (amount == 0) revert IFloorAmm.NothingToDo();
        _burnV2(launchId, place, amount, 0);
    }








    function burnV2(
        uint256 launchId,
        uint8 place,
        uint256 teamAmount,
        uint256 walletAmount,
        uint256 permitDeadline,
        uint8 v,
        bytes32 r,
        bytes32 s
    ) external nonReentrant {
        if (teamAmount == 0 && walletAmount == 0) revert IFloorAmm.NothingToDo();
        if (walletAmount != 0 && v != 0) {
            try IERC20Permit(_v2(launchId).token).permit(msg.sender, address(this), walletAmount, permitDeadline, v, r, s) {} catch {}
        }
        _burnV2(launchId, place, teamAmount, walletAmount);
    }


    function _burnV2(uint256 launchId, uint8 place, uint256 amount, uint256 walletAmount) internal {
        if (amount % TOKEN_SCALE != 0 || place >= PLACES) revert IFloorAmm.BadArgument();
        S.LaunchV2 storage L = _v2(launchId);
        S.RewardsV2 storage R = S.layout().rewards[launchId];
        address w = msg.sender;
        uint256 units = amount / TOKEN_SCALE;
        uint256[10] memory split;
        if (units != 0) {
            if (_payee(L, R, place) != w) revert IFloorAmm.RoleNotHeld();

            split = _split(launchId, L, R, address(0));
        } else {
            place = 0;
        }
        uint256 tb = R.teamBuyPart[place];
        uint256 sb = R.slotBoughtOwed[place];
        if (units > tb + sb) revert IFloorAmm.BurnTooLarge();
        uint256 balanceBefore = _teamHeld(L, R, w) * TOKEN_SCALE + IERC20(L.token).balanceOf(w);
        uint256 fromTb = units < tb ? units : tb;
        uint256 fromSb = units - fromTb;
        if (units != 0) {
            R.teamBuyPart[place] = uint64(tb - fromTb);
            if (fromSb != 0) {
                R.slotBoughtOwed[place] = uint64(sb - fromSb);
                R.slotBoughtTotal -= uint64(fromSb);
            }
            S.layout().held[L.token] -= amount;
            IFloorBurnV2(L.token).burn(amount);
        }
        if (walletAmount != 0) IFloorBurnV2(L.token).burnFrom(w, walletAmount);
        _covers(L.token);
        _burned(launchId, L, w, place, fromTb, walletAmount, balanceBefore, units == 0 ? 0 : tb + sb - units, split, fromSb);
    }



    function _teamHeld(S.LaunchV2 storage L, S.RewardsV2 storage R, address w) internal view returns (uint256 t) {
        for (uint256 i; i < PLACES; ++i) {
            if (_payee(L, R, i) == w) t += uint256(R.teamBuyPart[i]) + R.slotBoughtOwed[i];
        }
        if (w == L.creator) t += R.teamBuyOwed;
    }

    function _burned(
        uint256 id,
        S.LaunchV2 storage L,
        address w,
        uint8 place,
        uint256 fromTb,
        uint256 fromWallet,
        uint256 before,
        uint256 owedAfter,
        uint256[10] memory split,
        uint256 fromSb
    ) internal {
        uint8 role;
        if (w == L.creator) {
            role = 1;
        } else {
            S.RewardsV2 storage R = S.layout().rewards[id];
            for (uint256 i = 1; i < PLACES; ++i) {
                if (Sl.member(R, i) == w) role = 2;
            }
        }
        (uint256 sOut,,) = IFloorBurnV2(address(this)).circulatingOf(id);
        emit TokensBurnedV2(
            id,
            w,
            role,
            place,
            fromTb * TOKEN_SCALE,
            fromWallet,
            before,
            owedAfter * TOKEN_SCALE,
            split,
            uint256(L.supply) * TOKEN_SCALE,
            sOut * TOKEN_SCALE,
            Sq.priceX64(L.sqrtF),
            fromSb * TOKEN_SCALE
        );
    }
}
