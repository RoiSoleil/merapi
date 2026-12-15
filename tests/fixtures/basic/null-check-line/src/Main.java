public class Main {
    class K { int k() { return 1; } }

    static int sum(Main o) {
        return 1
            + o.new K().k();
    }

    static Object split(Main o) {
        Object x =
            o.new K();
        return x;
    }

    public static void main(String[] args) {
        Main o = new Main();
        System.out.println(sum(o) + " " + (split(o) != null));
    }
}
