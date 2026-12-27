/** {@link #gone()} {@link A} {@link #A()} @deprecated x */
@Deprecated class A<T> { /** {@link A} {@link #gone()} {@link A#gone()} {@link Object#finalize()} */ void m() { } /** @deprecated y */ @Deprecated void gone() { } class In { /** {@link #q()} {@link A} */ void q() { } } static class St { /** {@link #q()} */ @Deprecated void q() { } } }
class B { /** {@link A#gone()} {@link B#old()} {@link #old()} {@link Object#finalize()} */ void m() { } @Deprecated void old() { } /** {@link A.In} {@link SecurityManager} */ @Deprecated void n() { } }
class C<T> { /** {@link #old()} {@link C#old()} {@link C} {@link #f} */ void m() { } @Deprecated void old() { } @Deprecated int f; static class D { /** {@link #z} {@link #old()} */ void k() { } @Deprecated int z; } }
