class G<X> {
    class In {}
}

class Outer {
    class In {}

    class A<T> {
        public void m(In i, T t) {}

        public void n(G.In i, T t) {}
    }

    interface J {
        void m(Outer.In i, Object o);

        void n(G.In i, Object o);
    }

    abstract class C extends A<String> implements J {
        public void m(Outer.In i, String s) {}

        public void n(G.In i, String s) {}
    }
}
