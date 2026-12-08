class Main<T extends Number> {
    Main<?>.Inner.InnerMost x = null;
    Main<Inner.InnerMost>.Inner.InnerMost y = null;
    Object z = new Main<?>.Inner.InnerMost();

    static class Inner<S> {
        static class InnerMost {}
    }
}
