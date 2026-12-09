public class T {
    int f = 3;

    public T() {
        class Local {
            Local(T T.this) {
            }

            void m(Local Local.this) {
            }
        }
        super();
        new Local().m();
    }

    public static void main(String[] args) {
        System.out.println(new T().f);
    }
}
