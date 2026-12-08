public class EC {
    static value class V {
        int a = 5;
        int d = a + 1;
        int b;
        long c;
        V(int x) {
            b = x * d;
            c = b + 1;
            super();
        }
        V(long y) {
            c = y + a;
            b = (int) c;
            super();
        }
        V(String s) {
            b = s.length();
            c = 0;
            super();
        }
        public String toString() {
            return a + " " + b + " " + c + " " + d;
        }
    }

    public static void main(String[] args) {
        System.out.println(new V(3));
        System.out.println(new V(5L));
        System.out.println(new V("abcd"));
    }
}
