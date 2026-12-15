class S4 {
    void a(pd.E3 c) {
        c.take(() -> {
            undefinedA++;
        });
        c.take2(x -> {
            undefinedB++;
            return x.nope();
        });
        c.take2(s -> s.nope());
        c.take(() -> {
            int q = "s";
        });
    }
}
