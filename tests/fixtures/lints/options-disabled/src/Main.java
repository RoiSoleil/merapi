public class Main {
    private int v = 3;
    private int get() { return v; }
    public static void main(String[] args) {
        Main m = new Main();
        String s = "v=" + m.get() + ", " + 1.5 + 'c';
        s += m.v;
        System.out.println(s);
        for (int i = 0; i < 3; i++) s += i;
        System.out.println(s);
    }
}
