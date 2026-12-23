class Constructors {
    static class Base {
        Base(int x) { }
    }

    static Object local(int a, String b) {
        class Local extends Base {
            Local() {
                super(a);
                System.out.println(a + b);
            }
        }
        return new Local();
    }
}
