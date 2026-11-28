package p;

public class Base {
    int x = 5;
    public Base() { }
    public Base(Integer v) { System.out.println("Integer " + v); }
    public Base(Object v) { System.out.println("Object " + v); }
}
