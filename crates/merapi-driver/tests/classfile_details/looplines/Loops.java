package looplines;

class Loops {
    static Boolean B;
    boolean w(int x, int y) {
        while (x > 0
            && y > 0) {
            x--;
        }
        for (; x > 0
            || y > 0; x++) {
            y--;
        }
        do {
            x++;
        } while (x < 4
            && y < 5);
        if (x < 4
            && y < 5) {
            return x > 3
                && y > 2;
        }
        return true;
    }
    void u(boolean c, int z) {
        while (
            B
            && c) {
            z++;
        }
        do z++;
        while (
            B);
    }
    private boolean p;
    class In {
        void v(int z) {
            while (
                p) {
                z++;
            }
            while (
                (
                    false ? p :
                        z < 3)) {
                z++;
            }
        }
    }
}
