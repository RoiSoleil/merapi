class A<T extends T.X> { }
class B { <U extends U.Y> void m() {} }
class C<T extends C<T>.Inner> { class Inner {} }
