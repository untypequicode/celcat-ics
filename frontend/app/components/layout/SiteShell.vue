<template>
  <div>
    <a class="skip" href="#contenu">Aller au contenu</a>
    <LayoutSiteHeader />
    <main id="contenu" tabindex="-1" style="outline: none">
      <slot />
    </main>
    <LayoutSiteFooter />
  </div>
</template>
