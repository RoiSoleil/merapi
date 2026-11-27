public class Main {
    private int value;
    private static int instances = 0;
    static String log = "";
    int[] data = new int[2];
    {
        log += "init;";
    }
    static {
        log += "static;";
    }
    Main() {
        this(7);
        log += "Main();";
    }
    Main(int v) {
        value = v;
        instances++;
        log += "Main(int);";
    }
    int get() { return value; }
    void add(int d) { this.value += d; }
    private int twice() { return value * 2; }
    public String toString() { return "Main(" + value + ")"; }
    public static void main(String[] args) {
        Main m = new Main();
        m.add(3);
        System.out.println(m.get() + " " + m.twice() + " " + instances);
        System.out.println(m);
        System.out.println(log);
        Shape[] shapes = {new Circle(2), new Rect(), new Rect(4, 5)};
        for (Shape s : shapes) System.out.println(s.describe());
        System.out.println(Shape.created);
        Object o = shapes[0];
        System.out.println(o instanceof Circle);
        System.out.println(o instanceof Rect);
        Circle c = (Circle) o;
        System.out.println(c.area());
        m.value++;
        m.value += 10;
        System.out.println(m.value);
        m.data[1] = 5;
        m.data[1] *= 3;
        System.out.println(m.data[1]);
        Main other = new Main(1);
        System.out.println(m == other);
        System.out.println(m.equals(m));
        System.out.println(other.get());
        System.out.println(shapes[1].name);
    }
}
