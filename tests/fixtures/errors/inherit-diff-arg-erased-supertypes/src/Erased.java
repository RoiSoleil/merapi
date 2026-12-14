interface Erased {
    interface I0<E> { }
    interface I3 extends I0<String> { }
    interface I2<E> extends I3 { }
    abstract class T implements I2, I0<Integer> { }

    interface J0<E> { E get(); }
    interface J1 extends J0<String> { }
    interface J2<E> extends J1 { }
    abstract class U implements J2, J0 { }
}
