package pool.caselabels;

class Lab {
    private static final int A = 1, B = 2;
    interface Ids { int X = 1; int Y = 2; boolean T = true; }
    static class In {
        int m(int k) {
            switch (k) {
                case A: return 3;
                case B: return 4;
                default: return 5;
            }
        }
    }
    static class In2 {
        int m(int k) {
            switch (k) {
                case Ids.X: return 3;
                default: return 5;
            }
        }
    }
    static class In3 implements Ids {
        int m(int k) {
            return switch (k) {
                case X -> 3;
                case 2 + Ids.Y -> 6;
                default -> 5;
            };
        }
    }
    static class In4 {
        static final String S = "s";
        int m(String k) {
            switch (k) {
                case Other.S: return 3;
                default: return 5;
            }
        }
        int n(int k) {
            return k == Ids.Y ? 1 : k == Other.I ? 2 : 3;
        }
    }
}
class Other { static final String S = "q"; static final int I = 7; }
