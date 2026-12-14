package pc;
public class Outer {
    public static class In {}
    void m() { Object o = new Object() {}; class Loc {} }
}
