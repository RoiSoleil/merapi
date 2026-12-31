public class A {
    @Ann(m=foo)
    private NonExisting foo;
    private NonExisting bar;
}

@interface Ann {
    String m();
}
