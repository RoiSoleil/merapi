public class N {
    int x;
    String s;
    final int f;
    int h = 4;
    N(int v) {
        x = v;
        f = x + 1;
        int y = x + f;
        s = "a" + y;
        super();
        System.out.println(x + " " + y + " " + s + " " + f + " " + h);
    }
    public static void main(String[] args) {
        new N(3);
    }
}
