class Main {
    class Inner {
        int x;
    }
    class Generic<T> {}

    static boolean p;
    int i;
    int[] array;

    void m() {
        Object o = (null).new Inner();
        o = (i).new Inner();
        o = i.new Inner();
        o = this.i.new Inner() {};
        o = (1 + 2).new Missing();
        o = (p ? null : null).new Generic<>();
        o = "".length().new Generic<String>();
        o = (null).new Inner(y);
        int x = (i).new Inner().x;
        (i).new Inner();
        o = (array).new Inner();
        o = array.new Inner<>();
        o = array.new Generic<String>(1);
        o = o.new Generic<>();
    }

    Object n() {
        return (null).new Inner();
    }
}
