// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.28;








abstract contract HolderIndex {
    struct Pos {
        uint64 amount;
        bool flag;
        uint128 owed;
        uint128 indexSnap;
    }

    struct Book {
        uint128 index;
        uint64 w;
    }

    struct Totals {
        uint128 carry;
        uint128 bookedTotal;
        uint128 paidTotal;
    }

    Book internal hb;
    Totals internal ht;
    mapping(address => Pos) internal pos;



    function _settle(Book memory b, Pos memory p) internal pure {
        if (b.index != p.indexSnap) {
            p.owed += uint128((uint256(p.amount) * (b.index - p.indexSnap)) >> 64);
            p.indexSnap = b.index;
        }
    }



    function _touch(Book memory b, address a, uint64 cap, uint64 up) internal {
        Pos memory p = pos[a];
        _settle(b, p);
        if (p.amount > cap) {
            b.w -= p.amount - cap;
            p.amount = cap;
        }
        if (up != 0) {
            p.amount += up;
            b.w += up;
        }
        pos[a] = p;
    }


    function _release(Book memory b, address a) internal {
        Pos memory p = pos[a];
        _settle(b, p);
        b.w -= p.amount;
        ht.carry += p.owed;
        delete pos[a];
    }



    function _addReward(uint256 amount) internal {
        Book memory b = hb;
        Totals memory t = ht;
        t.bookedTotal += uint128(amount);
        uint256 total = amount + t.carry;
        uint256 step = b.w == 0 ? 0 : (total << 64) / b.w;
        if (step == 0 || step + b.index > type(uint128).max) {

            t.carry = uint128(total);
        } else {
            b.index += uint128(step);

            uint256 out = (step * b.w + (1 << 64) - 1) >> 64;
            t.carry = uint128(total - (out < total ? out : total));
            hb = b;
        }
        ht = t;
    }


    function _takeOwed(address a) internal returns (uint256 amt) {
        Book memory b = hb;
        Pos memory p = pos[a];
        _settle(b, p);
        amt = p.owed;
        p.owed = 0;
        ht.paidTotal += uint128(amt);
        pos[a] = p;
    }


    function _positionView(address a) internal view returns (Pos memory p) {
        p = pos[a];
        _settle(hb, p);
    }
}
