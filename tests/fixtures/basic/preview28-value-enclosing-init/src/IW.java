import java.util.function.IntSupplier;

public class IW {
    int size = 3;
    String name = "w";
    value class In {
        int z = size + 1;
        String n = name;
        int q;
        In(int q) { this.q = q + size; }
        In() { this(7); }
    }
    value class In2 {
        int a = size;
        int b = a * 2;
        In2(int x) {
            super();
        }
    }
    public static void main(String[] args) {
        int k = 5;
        String s = "s";
        value class Loc {
            int w = k * 2;
            String t = s + k;
            IntSupplier f = () -> k + 1;
            int u;
            Loc(int u) { this.u = u + w; }
        }
        IW o = new IW();
        System.out.println(o.new In().z + " " + o.new In().n + " " + o.new In(2).q + " " + o.new In2(1).b);
        Loc l = new Loc(4);
        System.out.println(l.w + " " + l.t + " " + l.f.getAsInt() + " " + l.u);
    }
}
