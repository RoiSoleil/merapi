class A {
    int f = 1;

    void m() {
        class Outer {
            int g() {
                return f;
            }

            class In extends Outer {
                class In2 extends In {
                }
            }

            static class Sn extends Outer {
                In i;
            }
        }
    }
}
