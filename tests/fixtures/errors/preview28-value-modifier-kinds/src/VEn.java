value enum VEn { A }
value record VRec(int x) {}
value interface VI {}
class VLoc {
    void m() {
        value enum LE { B }
        value record LR(int y) {}
        value class LC {}
        value interface LI {}
    }
}
