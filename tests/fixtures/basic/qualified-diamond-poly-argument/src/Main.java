public class Main {
    static class List<T> {}

    static class FooOuter {
        class Foo<T> {}
    }

    static <T> List<T> m(List<T> list, T item) {
        return list;
    }

    public static void main(String[] args) {
        m(new List<FooOuter.Foo<String>>(), new FooOuter().new Foo<>());
        m(new List<FooOuter.Foo<String>>(), new FooOuter().new Foo<>() {});
        System.out.println("ok");
    }
}
