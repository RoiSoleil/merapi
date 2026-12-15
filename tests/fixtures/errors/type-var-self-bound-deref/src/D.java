class D<T extends U.X, U> { }
class E<U, T extends U.X> { }
class F<T extends Comparable<T.X>> { }
class G<T extends java.util.List<? extends T.X>> { }
class H<T> extends java.util.ArrayList<T.X> { }
class I2 { <T extends T.X & Runnable> void m() {} <T extends Runnable & T.X> void n() {} }
