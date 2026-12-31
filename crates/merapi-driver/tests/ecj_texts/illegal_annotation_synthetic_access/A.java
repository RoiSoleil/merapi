@interface Marker {}

public class A {
    public class B {
        public void foo() {
            A. @Marker B.super.hashCode();
        }
    }
}
