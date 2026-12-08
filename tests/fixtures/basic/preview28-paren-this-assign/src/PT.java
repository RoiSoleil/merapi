public class PT {
    static value class V {
        private final int value;
        private final int twice;

        V(V original, int expected) {
            (this).value = original.value;
            ((this)).twice = value * 2;
            if (value != expected) {
                throw new IllegalStateException("got " + value);
            }
        }

        V(int value) {
            this.value = value;
            this.twice = value * 2;
        }
    }

    public static void main(String[] args) {
        V v = new V(new V(21), 21);
        System.out.println(v.value + " " + v.twice);
    }
}
