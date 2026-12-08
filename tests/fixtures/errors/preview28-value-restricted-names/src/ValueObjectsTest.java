class Test {
    value record;
    value value;
    value sealed;
    value @A1 [] f1;
    value f2[];
    value f2 @A1 [];
    value @A1 [] m1() {}
    value m2()[] {}
    value m2() @A1 [] {}
    value @A1 abstract sealed @A2 class C1 {}
    sealed @A1 value abstract @A2 class C2 {}
    non-sealed @A1 value abstract @A2 class C3 {}
}
@interface A1 {}
@interface A2 {}
