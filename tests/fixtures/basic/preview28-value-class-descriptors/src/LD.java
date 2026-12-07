public class LD {
    static value class P {
        final int x;
        P(int x) { this.x = x; }
    }
    static abstract value class A {}
    value class In {
        int k;
        In(int k) { this.k = k; }
        int outerSize() { return size; }
    }
    int size = 3;
    P p = new P(1);
    A a;
    static P twice(P p, A a, P[] all) { return new P(p.x * 2); }
    public static void main(String[] args) {
        LD ld = new LD();
        In in = ld.new In(4);
        System.out.println(twice(ld.p, null, null).x + " " + in.k + " " + in.outerSize());
    }
}
