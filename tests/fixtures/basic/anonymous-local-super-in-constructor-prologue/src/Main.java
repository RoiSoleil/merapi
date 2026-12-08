public class Main {
    Main() {}
    Main(Object o) {}
    void foo() {
        class One extends Main {}
        class Two extends Main {
            Two() {
                super(new One());
            }
        }
        class Three extends Main {
            Three() {
                super(new One() {});
            }
        }
    }
}
