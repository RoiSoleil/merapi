class N {
    void m() {
        class Local {
            static class Foo {
                void m() {
                    new Local();
                }
            }
        }
    }
    void sup() {
        class Local {
            static class Foo {
                void m() {
                    class Sub extends Local { };
                }
            }
        }
    }
}
