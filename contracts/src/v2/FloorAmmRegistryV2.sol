// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IFloorAmm} from "../interfaces/IFloorAmm.sol";
import {IRegistries} from "../interfaces/IRegistries.sol";
import {FloorStorage} from "../FloorStorage.sol";
import {FloorBookStorage as S} from "./storage/FloorBookStorage.sol";
import {PresetCodecV2 as C} from "./codec/PresetCodecV2.sol";






contract FloorAmmRegistryV2 is FloorStorage {

    uint8 internal constant PRESET_RETIRED = 2;

    address public immutable nextModule;

    constructor(address next_) {
        nextModule = next_;
    }

    fallback() external payable {
        address m = nextModule;
        assembly ("memory-safe") {
            calldatacopy(0, 0, calldatasize())
            let ok := delegatecall(gas(), m, 0, calldatasize(), 0, 0)
            returndatacopy(0, 0, returndatasize())
            switch ok
            case 0 { revert(0, returndatasize()) }
            default { return(0, returndatasize()) }
        }
    }




    function addPreset(uint8 id, bytes calldata row) external onlyAuthority {
        S.Layout storage v = S.layout();
        uint8 next = _next(v);
        if (id == 0 || id == PRESET_RETIRED || id != next) revert IFloorAmm.PresetIdNotNext();
        bytes32 h = _checked(row);
        v.nextPresetId = _after(id);
        v.presetRow[id] = row;
        v.presetRowVersion[id] = 1;
        v.presetMeta[id] = S.PresetMetaV2({enabled: true, deleted: false, rowHash: h});
        emit IRegistries.PresetWritten(id, 1, true, false);
    }


    function updatePreset(uint8 id, bytes calldata row) external onlyAuthority {
        S.Layout storage v = S.layout();
        S.PresetMetaV2 storage P = _row(v, id);
        P.rowHash = _checked(row);
        uint32 ver = v.presetRowVersion[id] + 1;
        v.presetRowVersion[id] = ver;
        v.presetRow[id] = row;
        emit IRegistries.PresetWritten(id, ver, P.enabled, false);
    }

    function setPresetEnabled(uint8 id, bool enabled) external onlyAuthority {
        S.Layout storage v = S.layout();
        S.PresetMetaV2 storage P = _row(v, id);
        P.enabled = enabled;
        emit IRegistries.PresetWritten(id, v.presetRowVersion[id], enabled, false);
    }


    function deletePreset(uint8 id) external onlyAuthority {
        S.Layout storage v = S.layout();
        S.PresetMetaV2 storage P = _row(v, id);
        P.deleted = true;
        P.enabled = false;
        emit IRegistries.PresetWritten(id, v.presetRowVersion[id], false, true);
    }



    function nextPresetId() external view returns (uint8) {
        return _next(S.layout());
    }


    function presetRow(uint8 id) external view returns (IRegistries.PresetRow memory r) {
        S.Layout storage v = S.layout();
        S.PresetMetaV2 storage P = v.presetMeta[id];
        r = IRegistries.PresetRow({
            id: id,
            enabled: P.enabled,
            deleted: P.deleted,
            rowVersion: v.presetRowVersion[id],
            specHash: P.rowHash,
            spec: v.presetRow[id]
        });
    }


    function checkPreset(bytes calldata row) external view returns (bool ok) {
        try FloorAmmRegistryV2(payable(address(this))).rowHashOf(row) returns (bytes32) {
            return true;
        } catch {
            return false;
        }
    }


    function rowHashOf(bytes calldata row) external pure returns (bytes32) {
        return _checked(row);
    }



    function _checked(bytes calldata row) internal pure returns (bytes32) {
        bytes memory b = row;
        C.specOk(C.decode(b));
        return C.rowHash(b);
    }

    function _row(S.Layout storage v, uint8 id) internal view returns (S.PresetMetaV2 storage P) {
        if (v.presetRowVersion[id] == 0) revert IFloorAmm.PresetInvalid();
        P = v.presetMeta[id];
        if (P.deleted) revert IFloorAmm.PresetDeleted();
    }

    function _next(S.Layout storage v) internal view returns (uint8 n) {
        n = v.nextPresetId;
        if (n == 0) n = 1;
    }


    function _after(uint8 id) internal pure returns (uint8) {
        uint256 n = uint256(id) + 1;
        if (n == PRESET_RETIRED) ++n;
        if (n > type(uint8).max) revert IFloorAmm.PresetIdNotNext();
        return uint8(n);
    }
}
