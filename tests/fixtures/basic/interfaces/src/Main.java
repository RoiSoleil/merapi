interface Counter {
    int next();
}

class English implements Greeter {
    public String name() { return "world"; }
}

class Loud implements Greeter, Counter {
    int n;
    public String name() { return "WORLD"; }
    public String greet() { return name().toLowerCase() + "?"; }
    public int next() { return ++n; }
}

public class Main {
    static String use(Greeter g) { return g.greet(); }
    public static void main(String[] args) {
        Greeter g = new English();
        System.out.println(use(g));
        Counter c = new Loud();
        c.next();
        System.out.println(c.next());
        System.out.println(Greeter.PREFIX.length());
        System.out.println(Greeter.suffix());
        Object o = c;
        System.out.println(o instanceof Greeter);
        Greeter g2 = (Greeter) o;
        System.out.println(g2.name());
        System.out.println(g2.hashCode() == o.hashCode());
    }
}
